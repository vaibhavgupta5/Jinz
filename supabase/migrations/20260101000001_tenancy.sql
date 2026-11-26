-- Tenancy: orgs, members, invites, audit log, secrets.
create extension if not exists pgcrypto;

create type org_role as enum ('owner', 'admin', 'marketer', 'agent');

create function set_updated_at() returns trigger language plpgsql as $$
begin
  new.updated_at = now();
  return new;
end $$;

create table orgs (
  id uuid primary key default gen_random_uuid(),
  name text not null,
  industry text,
  timezone text not null default 'Asia/Kolkata',
  plan text not null default 'free',
  credit_low_threshold_paise bigint not null default 10000,
  created_by uuid references auth.users (id),
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);

create table org_members (
  org_id uuid not null references orgs (id) on delete cascade,
  user_id uuid not null references auth.users (id) on delete cascade,
  role org_role not null,
  status text not null default 'active' check (status in ('active', 'disabled')),
  created_at timestamptz not null default now(),
  primary key (org_id, user_id)
);
create index org_members_user_idx on org_members (user_id);

create table invites (
  id uuid primary key default gen_random_uuid(),
  org_id uuid not null references orgs (id) on delete cascade,
  email text not null,
  role org_role not null,
  token_hash bytea not null unique,
  expires_at timestamptz not null,
  accepted_at timestamptz,
  created_by uuid references auth.users (id),
  created_at timestamptz not null default now()
);
create index invites_org_idx on invites (org_id);

create table audit_log (
  id bigint generated always as identity primary key,
  org_id uuid not null references orgs (id) on delete cascade,
  actor_id uuid,
  action text not null,
  target_type text,
  target_id text,
  meta jsonb not null default '{}',
  ip inet,
  created_at timestamptz not null default now()
);
create index audit_log_org_idx on audit_log (org_id, created_at desc);

-- Secrets. Never readable by the `authenticated` role (no policies on these tables).
create table org_keys (
  org_id uuid primary key references orgs (id) on delete cascade,
  wrapped_dek bytea not null,
  key_version int not null default 1,
  created_at timestamptz not null default now()
);

create table provider_keys (
  id uuid primary key default gen_random_uuid(),
  org_id uuid not null references orgs (id) on delete cascade,
  provider text not null check (provider in ('gemini', 'openai', 'anthropic', 'sarvam')),
  label text,
  ciphertext bytea not null,
  nonce bytea not null,
  last4 text not null,
  status text not null default 'unknown' check (status in ('valid', 'invalid', 'unknown')),
  last_tested_at timestamptz,
  models_cache jsonb,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now(),
  unique (org_id, provider)
);

create trigger orgs_updated before update on orgs for each row execute function set_updated_at();
create trigger provider_keys_updated before update on provider_keys for each row execute function set_updated_at();
