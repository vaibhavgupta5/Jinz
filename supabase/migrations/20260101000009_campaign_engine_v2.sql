-- Campaign engine v2: retries, pacing, scheduling, several numbers, A/B variants, cloning.
alter table campaigns
  add column if not exists pacing jsonb not null default '{}',
  add column if not exists retry jsonb not null default '{}',
  add column if not exists parent_campaign_id uuid references campaigns (id) on delete set null;

alter table campaign_recipients
  add column if not exists next_attempt_at timestamptz,
  add column if not exists error_kind text,
  add column if not exists account_id uuid references wa_accounts (id) on delete set null,
  add column if not exists variant text;

create index if not exists campaign_recipients_due_idx
  on campaign_recipients (campaign_id, status, next_attempt_at);

-- One row per try, so a retry can never double-send and a crash leaves a visible "uncertain" row.
create table if not exists campaign_recipient_attempts (
  id uuid primary key default gen_random_uuid(),
  org_id uuid not null references orgs (id) on delete cascade,
  campaign_id uuid not null references campaigns (id) on delete cascade,
  contact_id uuid not null references contacts (id) on delete cascade,
  attempt_no int not null,
  account_id uuid references wa_accounts (id) on delete set null,
  status text not null default 'sending' check (status in ('sending', 'sent', 'failed', 'uncertain')),
  error text,
  error_kind text,
  wa_message_id text,
  started_at timestamptz not null default now(),
  finished_at timestamptz,
  unique (campaign_id, contact_id, attempt_no)
);
create index if not exists attempts_account_idx on campaign_recipient_attempts (account_id, started_at desc);
create index if not exists attempts_stuck_idx on campaign_recipient_attempts (status, started_at) where status = 'sending';

alter table campaign_recipient_attempts enable row level security;
create policy attempts_read on campaign_recipient_attempts for select using (is_member(org_id));

-- The engine writes a beat every few seconds; the watchdog reads its age.
create table if not exists engine_heartbeat (
  id int primary key default 1 check (id = 1),
  beat_at timestamptz not null default now()
);
alter table engine_heartbeat enable row level security;
