-- Live cards for the Build a card GitHub Pages version.
-- Run this once in your Supabase project: Dashboard -> SQL Editor -> New query -> paste -> Run.
--
-- Design: anyone holding a card's id (a random UUID) can read it and add notes.
-- Secret keys live in separate tables that the public API can never read, so
-- realtime broadcasts and SELECTs never expose them. All writes go through the
-- functions below, which check those keys.


create table if not exists public.cards (
  id         uuid primary key default gen_random_uuid(),
  state      jsonb not null default '{}'::jsonb,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now(),
  constraint cards_state_size check (pg_column_size(state) < 250000)
);

create table if not exists public.notes (
  id         uuid primary key default gen_random_uuid(),
  card_id    uuid not null references public.cards(id) on delete cascade,
  data       jsonb not null,
  created_at timestamptz not null default now(),
  constraint notes_data_size check (pg_column_size(data) < 200000)
);
create index if not exists notes_card_idx on public.notes(card_id);
alter table public.notes replica identity full;   -- so deletes reach realtime with card_id

create table if not exists public.card_keys (
  card_id  uuid primary key references public.cards(id) on delete cascade,
  edit_key uuid not null default gen_random_uuid()
);
create table if not exists public.note_keys (
  note_id  uuid primary key references public.notes(id) on delete cascade,
  note_key uuid not null default gen_random_uuid()
);

alter table public.cards     enable row level security;
alter table public.notes     enable row level security;
alter table public.card_keys enable row level security;   -- no policies: unreadable from the API
alter table public.note_keys enable row level security;

drop policy if exists "cards are readable by id" on public.cards;
create policy "cards are readable by id" on public.cards for select using (true);
drop policy if exists "notes are readable by card" on public.notes;
create policy "notes are readable by card" on public.notes for select using (true);

grant select on public.cards, public.notes to anon, authenticated;
revoke insert, update, delete on public.cards, public.notes from anon, authenticated;
revoke all on public.card_keys, public.note_keys from anon, authenticated;

create or replace function public.create_card(p_state jsonb)
returns table(id uuid, edit_key uuid)
language plpgsql security definer set search_path = public as $$
declare v_id uuid;
begin
  insert into cards(state) values (coalesce(p_state, '{}'::jsonb)) returning cards.id into v_id;
  insert into card_keys(card_id) values (v_id);
  return query select k.card_id, k.edit_key from card_keys k where k.card_id = v_id;
end $$;

create or replace function public.update_card(p_id uuid, p_key uuid, p_state jsonb)
returns void
language plpgsql security definer set search_path = public as $$
begin
  if not exists (select 1 from card_keys where card_id = p_id and edit_key = p_key) then
    raise exception 'not allowed';
  end if;
  update cards set state = p_state, updated_at = now() where cards.id = p_id;
end $$;

create or replace function public.add_note(p_card uuid, p_data jsonb)
returns table(id uuid, note_key uuid)
language plpgsql security definer set search_path = public as $$
declare v_id uuid;
begin
  if not exists (select 1 from cards where cards.id = p_card) then raise exception 'no such card'; end if;
  if (select count(*) from notes where card_id = p_card) >= 300 then raise exception 'card full'; end if;
  insert into notes(card_id, data) values (p_card, p_data) returning notes.id into v_id;
  insert into note_keys(note_id) values (v_id);
  return query select k.note_id, k.note_key from note_keys k where k.note_id = v_id;
end $$;

-- A note can be changed by its author (note key) or by the card's organizer (edit key).
create or replace function public.update_note(p_id uuid, p_key uuid, p_data jsonb)
returns void
language plpgsql security definer set search_path = public as $$
begin
  if not exists (
    select 1 from notes n
    where n.id = p_id and (
      exists (select 1 from note_keys k where k.note_id = n.id and k.note_key = p_key) or
      exists (select 1 from card_keys c where c.card_id = n.card_id and c.edit_key = p_key))
  ) then raise exception 'not allowed'; end if;
  update notes set data = p_data where notes.id = p_id;
end $$;

create or replace function public.delete_note(p_id uuid, p_key uuid)
returns void
language plpgsql security definer set search_path = public as $$
begin
  if not exists (
    select 1 from notes n
    where n.id = p_id and (
      exists (select 1 from note_keys k where k.note_id = n.id and k.note_key = p_key) or
      exists (select 1 from card_keys c where c.card_id = n.card_id and c.edit_key = p_key))
  ) then raise exception 'not allowed'; end if;
  delete from notes where notes.id = p_id;
end $$;

revoke all on function public.create_card(jsonb), public.update_card(uuid, uuid, jsonb),
  public.add_note(uuid, jsonb), public.update_note(uuid, uuid, jsonb), public.delete_note(uuid, uuid) from public;
grant execute on function public.create_card(jsonb), public.update_card(uuid, uuid, jsonb),
  public.add_note(uuid, jsonb), public.update_note(uuid, uuid, jsonb), public.delete_note(uuid, uuid) to anon, authenticated;

-- Realtime: only the tables without secrets.
do $$ begin
  begin alter publication supabase_realtime add table public.notes; exception when duplicate_object or undefined_object then null; end;
  begin alter publication supabase_realtime add table public.cards; exception when duplicate_object or undefined_object then null; end;
end $$;

-- Short share links: a link like  …/#k7Qm2x  points at one row here.
-- mode 'c' opens it for signing (pass it on), 'p' opens the finished card read-only.
-- Rows are written only through create_share and can be read by anyone with the code.
create table if not exists public.shares (
  id text primary key,
  data text not null,
  created_at timestamptz not null default now(),
  constraint shares_data_size check (length(data) < 200000)
);
alter table public.shares add column if not exists mode text not null default 'p';
alter table public.shares drop constraint if exists shares_mode_check;
alter table public.shares add constraint shares_mode_check check (mode in ('c', 'p'));
alter table public.shares enable row level security;
drop policy if exists "shares are readable by code" on public.shares;
create policy "shares are readable by code" on public.shares for select using (true);
grant select on public.shares to anon, authenticated;

drop function if exists public.create_share(text);
create or replace function public.create_share(p_data text, p_mode text default 'p')
returns text
language plpgsql
security definer
set search_path = public
as $$
declare
  abc constant text := 'abcdefghijkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789';
  code text;
begin
  if p_data is null or length(p_data) < 2 or length(p_data) >= 200000 then
    raise exception 'card link is empty or too large';
  end if;
  if left(p_data, 1) not in ('y', 'z', 'j') then
    raise exception 'not a card link';
  end if;
  if p_mode is null or p_mode not in ('c', 'p') then
    raise exception 'unknown link type';
  end if;
  loop
    code := '';
    for i in 1..6 loop
      code := code || substr(abc, 1 + floor(random() * length(abc))::int, 1);
    end loop;
    begin
      insert into public.shares (id, data, mode) values (code, p_data, p_mode);
      return code;
    exception when unique_violation then
      -- try another code
    end;
  end loop;
end;
$$;
revoke all on function public.create_share(text, text) from public;
grant execute on function public.create_share(text, text) to anon, authenticated;
