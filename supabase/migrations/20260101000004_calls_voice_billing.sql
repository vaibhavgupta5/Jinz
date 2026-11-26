-- Phone numbers, calls, agents, voices, clips, credits, compliance.
create table phone_numbers (
  id uuid primary key default gen_random_uuid(),
  org_id uuid not null references orgs (id) on delete cascade,
  carrier text not null check (carrier in ('plivo', 'exotel')),
  carrier_ref text,
  e164 text not null unique,
  kind text not null default 'local' check (kind in ('local', 'tollfree', 'mobile')),
  monthly_paise bigint not null default 0,
  inbound_route jsonb not null default '{}',
  outbound_cli_allowed boolean not null default true,
  dlt_series text,
  status text not null default 'active',
  created_at timestamptz not null default now()
);

create table agents (
  id uuid primary key default gen_random_uuid(),
  org_id uuid not null references orgs (id) on delete cascade,
  name text not null,
  template text,
  language text not null default 'hinglish' check (language in ('hi', 'en', 'hinglish')),
  greeting jsonb not null default '{}',
  instructions text not null default '',
  knowledge text not null default '',
  collect_fields jsonb not null default '[]',
  handoff jsonb not null default '{}',
  ending jsonb not null default '{}',
  brain jsonb not null default '{}',
  voice_id uuid,
  tools jsonb not null default '[]',
  limits jsonb not null default '{}',
  version int not null default 1,
  status text not null default 'draft',
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);

create table voices (
  id uuid primary key default gen_random_uuid(),
  org_id uuid references orgs (id) on delete cascade, -- null = global voice
  engine text not null check (engine in ('sarvam', 'free', 'browser')),
  external_voice_id text not null,
  name text not null,
  language text,
  gender text,
  sample_key text,
  is_default boolean not null default false
);

create table audio_clips (
  id uuid primary key default gen_random_uuid(),
  org_id uuid not null references orgs (id) on delete cascade,
  name text not null,
  original_key text not null,
  call_key text,
  wa_key text,
  duration_ms int,
  loudness_lufs real,
  peaks jsonb,
  uploaded_by uuid references auth.users (id),
  created_at timestamptz not null default now()
);

create table tts_cache (
  hash text primary key,
  key text not null,
  format text not null,
  bytes int not null,
  last_used_at timestamptz not null default now()
);

create table calls (
  id uuid primary key default gen_random_uuid(),
  org_id uuid not null references orgs (id) on delete cascade,
  carrier text not null,
  carrier_call_id text,
  direction text not null check (direction in ('inbound', 'outbound')),
  from_e164 text,
  to_e164 text,
  contact_id uuid references contacts (id) on delete set null,
  phone_number_id uuid references phone_numbers (id) on delete set null,
  handled_by text check (handled_by in ('ai', 'human', 'voicemail', 'ivr')),
  agent_id uuid references agents (id) on delete set null,
  user_id uuid references auth.users (id) on delete set null,
  campaign_id uuid references campaigns (id) on delete set null,
  status text not null default 'queued'
    check (status in ('queued', 'ringing', 'in_progress', 'completed', 'busy', 'no_answer', 'failed', 'canceled')),
  started_at timestamptz,
  answered_at timestamptz,
  ended_at timestamptz,
  duration_sec int,
  recording_key text,
  recording_consent_played boolean not null default false,
  transcript jsonb,
  summary text,
  outcome text,
  captured jsonb,
  cost_paise bigint not null default 0,
  llm_usage jsonb,
  created_at timestamptz not null default now(),
  unique (carrier, carrier_call_id)
);
create index calls_org_idx on calls (org_id, created_at desc);

-- Credits: append-only ledger, balance computed under a row lock by the API.
create table credit_ledger (
  id bigint generated always as identity primary key,
  org_id uuid not null references orgs (id) on delete cascade,
  entry_type text not null check (entry_type in ('topup', 'usage', 'hold', 'release', 'refund', 'adjustment')),
  amount_paise bigint not null,
  balance_after_paise bigint not null,
  ref_type text,
  ref_id text,
  meta jsonb not null default '{}',
  created_at timestamptz not null default now()
);
create index credit_ledger_org_idx on credit_ledger (org_id, id desc);

create table credit_holds (
  id uuid primary key default gen_random_uuid(),
  org_id uuid not null references orgs (id) on delete cascade,
  ref_type text not null,
  ref_id text not null,
  amount_paise bigint not null check (amount_paise >= 0),
  status text not null default 'open' check (status in ('open', 'settled', 'released')),
  created_at timestamptz not null default now(),
  unique (ref_type, ref_id)
);

create table rates (
  key text not null,
  unit text not null,
  price_paise bigint not null,
  effective_from timestamptz not null default now(),
  primary key (key, effective_from)
);

create table payments (
  id uuid primary key default gen_random_uuid(),
  org_id uuid not null references orgs (id) on delete cascade,
  razorpay_order_id text not null unique,
  razorpay_payment_id text unique,
  amount_paise bigint not null,
  gst_paise bigint not null default 0,
  status text not null default 'created',
  invoice_no text,
  invoice_key text,
  created_at timestamptz not null default now()
);

create table compliance_profiles (
  org_id uuid primary key references orgs (id) on delete cascade,
  legal_name text,
  gstin text,
  address text,
  dlt_entity_id text,
  dlt_telemarketer_id text,
  calling_hours jsonb not null default '{"start": "09:00", "end": "21:00"}',
  recording_notice_clip_id uuid,
  ai_disclosure_text text,
  status text not null default 'incomplete' check (status in ('incomplete', 'submitted', 'approved')),
  updated_at timestamptz not null default now()
);

create table consents (
  id uuid primary key default gen_random_uuid(),
  org_id uuid not null references orgs (id) on delete cascade,
  contact_id uuid not null references contacts (id) on delete cascade,
  channel text not null check (channel in ('wa', 'call')),
  purpose text,
  source text,
  evidence jsonb,
  captured_at timestamptz not null default now(),
  withdrawn_at timestamptz
);

create trigger agents_updated before update on agents for each row execute function set_updated_at();

insert into rates (key, unit, price_paise) values
  ('call.outbound.per_min', 'minute', 100),
  ('call.inbound.per_min', 'minute', 60),
  ('sarvam.stt.per_min', 'minute', 50),
  ('sarvam.tts.per_10k_chars', '10k_chars', 3000);
