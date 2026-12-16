// Optional: connect a Supabase project to turn on live cards (real-time signing and short links).
// Fill in both values from Supabase -> Project Settings -> API, then push. Leave them empty to
// use link-only sharing. The anon key is meant to be public; the database rules in
// supabase/schema.sql keep the secret keys unreadable.
window.CARD_CONFIG = {
  supabaseUrl: "",      // e.g. "https://abcdefghijkl.supabase.co"
  supabaseAnonKey: ""   // the "anon public" key
};
