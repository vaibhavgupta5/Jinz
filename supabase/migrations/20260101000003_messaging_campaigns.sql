-- Inbox, campaigns, automations, templates.
create table conversations (
  id uuid primary key default gen_random_uuid(),
  org_id uuid not null references orgs (id) on delete cascade,
  contact_id uuid not null references contacts (id) on delete cascade,
  wa_account_id uuid not null references wa_accounts (id) on delete cascade,
  status text not null default 'open' check (status in ('open', 'closed')),
  assignee_id uuid references auth.users (id),
  last_message_at timestamptz,
  unread_count int not null default 0,
  created_at timestamptz not null default now(),
  unique (wa_account_id, contact_id)
);
create index conversations_org_idx on conversations (org_id, last_message_at desc);

create table campaigns (
  id uuid primary key default gen_random_uuid(),
  org_id uuid not null references orgs (id) on delete cascade,
  name text not null,
  goal text not null check (goal in ('wa_broadcast', 'ai_calls', 'voice_broadcast', 'human_calls')),
  status text not null default 'draft'
    check (status in ('draft', 'scheduled', 'running', 'paused', 'completed', 'stopped', 'failed')),
  audience_id uuid references audiences (id),
  wa_account_ids uuid[] not null default '{}',
  agent_id uuid,
  content jsonb not null default '{}',
  schedule jsonb not null default '{}',
  estimate_paise bigint not null default 0,
  spent_paise bigint not null default 0,
  stats jsonb not null default '{}',
  created_by uuid references auth.users (id),
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);
create index campaigns_org_idx on campaigns (org_id, created_at desc);

create table messages (
  id uuid primary key default gen_random_uuid(),
  org_id uuid not null references orgs (id) on delete cascade,
  conversation_id uuid not null references conversations (id) on delete cascade,
  direction text not null check (direction in ('in', 'out')),
  wa_message_id text,
  kind text not null check (kind in ('text', 'image', 'video', 'audio', 'document', 'sticker', 'location', 'system')),
  body text,
  media_key text,
  status text not null default 'queued' check (status in ('queued', 'sent', 'delivered', 'read', 'failed')),
  error text,
  campaign_id uuid references campaigns (id) on delete set null,
  sent_by text not null default 'user' check (sent_by in ('user', 'campaign', 'automation', 'agent')),
  created_at timestamptz not null default now()
);
create index messages_conv_idx on messages (conversation_id, created_at desc);
create index messages_campaign_idx on messages (campaign_id) where campaign_id is not null;

create table notes (
  id uuid primary key default gen_random_uuid(),
  org_id uuid not null references orgs (id) on delete cascade,
  contact_id uuid not null references contacts (id) on delete cascade,
  author_id uuid references auth.users (id),
  body text not null,
  created_at timestamptz not null default now()
);

create table quick_replies (
  id uuid primary key default gen_random_uuid(),
  org_id uuid not null references orgs (id) on delete cascade,
  shortcut text not null,
  body text not null,
  unique (org_id, shortcut)
);

create table message_templates (
  id uuid primary key default gen_random_uuid(),
  org_id uuid not null references orgs (id) on delete cascade,
  name text not null,
  body text not null,
  media_key text,
  variables text[] not null default '{}',
  created_at timestamptz not null default now()
);

create table campaign_recipients (
  campaign_id uuid not null references campaigns (id) on delete cascade,
  contact_id uuid not null references contacts (id) on delete cascade,
  org_id uuid not null references orgs (id) on delete cascade,
  status text not null default 'pending',
  attempt int not null default 0,
  last_error text,
  message_id uuid,
  call_id uuid,
  outcome text,
  updated_at timestamptz not null default now(),
  primary key (campaign_id, contact_id)
);

create table automations (
  id uuid primary key default gen_random_uuid(),
  org_id uuid not null references orgs (id) on delete cascade,
  name text not null,
  status text not null default 'draft' check (status in ('draft', 'on', 'off')),
  trigger jsonb not null default '{}',
  steps jsonb not null default '[]',
  version int not null default 1,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);

create table automation_runs (
  id uuid primary key default gen_random_uuid(),
  org_id uuid not null references orgs (id) on delete cascade,
  automation_id uuid not null references automations (id) on delete cascade,
  automation_version int not null,
  contact_id uuid not null references contacts (id) on delete cascade,
  status text not null default 'running',
  current_step int not null default 0,
  next_run_at timestamptz,
  context jsonb not null default '{}'
);
create index automation_runs_due_idx on automation_runs (next_run_at) where status = 'running';

create trigger campaigns_updated before update on campaigns for each row execute function set_updated_at();
create trigger automations_updated before update on automations for each row execute function set_updated_at();
