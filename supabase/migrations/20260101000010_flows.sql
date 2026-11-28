-- Flows: a graph of steps that moves each contact along, with waits, branches and timers.
create table if not exists flows (
  id uuid primary key default gen_random_uuid(),
  org_id uuid not null references orgs (id) on delete cascade,
  name text not null,
  status text not null default 'draft' check (status in ('draft', 'on', 'off')),
  graph jsonb not null default '{"nodes": [], "edges": []}',
  settings jsonb not null default '{}',
  version int not null default 1,
  stats jsonb not null default '{}',
  created_by uuid references auth.users (id),
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);
create index if not exists flows_org_idx on flows (org_id, updated_at desc);

create table if not exists flow_runs (
  id uuid primary key default gen_random_uuid(),
  org_id uuid not null references orgs (id) on delete cascade,
  flow_id uuid not null references flows (id) on delete cascade,
  contact_id uuid not null references contacts (id) on delete cascade,
  node_id text,
  status text not null default 'running' check (status in ('running', 'waiting', 'done', 'stopped', 'failed')),
  wake_at timestamptz,
  context jsonb not null default '{}',
  steps int not null default 0,
  note text,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);
-- A person is in a given flow at most once at a time.
create unique index if not exists flow_runs_active_idx on flow_runs (flow_id, contact_id) where status in ('running', 'waiting');
create index if not exists flow_runs_due_idx on flow_runs (wake_at) where status in ('running', 'waiting');
create index if not exists flow_runs_flow_idx on flow_runs (flow_id, updated_at desc);

create table if not exists flow_run_events (
  id bigint generated always as identity primary key,
  run_id uuid not null references flow_runs (id) on delete cascade,
  node_id text,
  event text not null,
  detail jsonb not null default '{}',
  at timestamptz not null default now()
);
create index if not exists flow_run_events_idx on flow_run_events (run_id, id);

alter table flows enable row level security;
alter table flow_runs enable row level security;
alter table flow_run_events enable row level security;
create policy flows_read on flows for select using (is_member(org_id));
create policy flow_runs_read on flow_runs for select using (is_member(org_id));
create policy flow_run_events_read on flow_run_events for select using (exists (select 1 from flow_runs r where r.id = run_id and is_member(r.org_id)));
create trigger flows_updated before update on flows for each row execute function set_updated_at();
