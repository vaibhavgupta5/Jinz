-- WhatsApp numbers, contacts, audiences, imports.
create table wa_accounts (
  id uuid primary key default gen_random_uuid(),
  org_id uuid not null references orgs (id) on delete cascade,
  display_name text,
  phone_e164 text,
  status text not null default 'pending_qr'
    check (status in ('pending_qr', 'connected', 'reconnecting', 'logged_out', 'banned_suspected')),
  speed_preset text not null default 'safe' check (speed_preset in ('safe', 'normal', 'fast')),
  warmup_started_at timestamptz,
  daily_cap int not null default 300,
  health_score smallint not null default 100 check (health_score between 0 and 100),
  last_seen_at timestamptz,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);
create index wa_accounts_org_idx on wa_accounts (org_id);

-- Encrypted session/key material. No RLS policies: service role only.
create table wa_sessions (
  wa_account_id uuid primary key references wa_accounts (id) on delete cascade,
  ciphertext bytea not null,
  nonce bytea not null,
  updated_at timestamptz not null default now()
);

create table wa_daily_counters (
  wa_account_id uuid not null references wa_accounts (id) on delete cascade,
  day date not null,
  sent int not null default 0,
  failed int not null default 0,
  primary key (wa_account_id, day)
);

create table contacts (
  id uuid primary key default gen_random_uuid(),
  org_id uuid not null references orgs (id) on delete cascade,
  name text,
  phone_e164 text not null,
  email text,
  tags text[] not null default '{}',
  fields jsonb not null default '{}',
  wa_consent text not null default 'unknown' check (wa_consent in ('unknown', 'opted_in', 'opted_out')),
  call_consent text not null default 'unknown' check (call_consent in ('unknown', 'opted_in', 'opted_out')),
  dnd_status text not null default 'unknown' check (dnd_status in ('unknown', 'dnd', 'not_dnd')),
  dnd_checked_at timestamptz,
  owner_id uuid references auth.users (id),
  last_activity_at timestamptz,
  source text,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now(),
  unique (org_id, phone_e164)
);
create index contacts_org_tags_idx on contacts using gin (tags);
create index contacts_org_activity_idx on contacts (org_id, last_activity_at desc);

create table custom_fields (
  id uuid primary key default gen_random_uuid(),
  org_id uuid not null references orgs (id) on delete cascade,
  key text not null,
  label text not null,
  type text not null check (type in ('text', 'number', 'date', 'select')),
  options jsonb,
  unique (org_id, key)
);

create table audiences (
  id uuid primary key default gen_random_uuid(),
  org_id uuid not null references orgs (id) on delete cascade,
  name text not null,
  kind text not null check (kind in ('filter', 'static')),
  filter jsonb,
  cached_count int,
  cached_reachable int,
  counted_at timestamptz,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);

create table audience_members (
  audience_id uuid not null references audiences (id) on delete cascade,
  contact_id uuid not null references contacts (id) on delete cascade,
  org_id uuid not null references orgs (id) on delete cascade,
  primary key (audience_id, contact_id)
);

create table suppression (
  id uuid primary key default gen_random_uuid(),
  org_id uuid not null references orgs (id) on delete cascade,
  phone_e164 text not null,
  channel text not null check (channel in ('wa', 'call', 'all')),
  reason text,
  created_at timestamptz not null default now(),
  unique (org_id, phone_e164, channel)
);

create table imports (
  id uuid primary key default gen_random_uuid(),
  org_id uuid not null references orgs (id) on delete cascade,
  file_key text not null,
  mapping jsonb,
  status text not null default 'uploaded',
  totals jsonb,
  error_report_key text,
  created_by uuid references auth.users (id),
  created_at timestamptz not null default now()
);

create trigger wa_accounts_updated before update on wa_accounts for each row execute function set_updated_at();
create trigger contacts_updated before update on contacts for each row execute function set_updated_at();
create trigger audiences_updated before update on audiences for each row execute function set_updated_at();
