-- Row level security. The Rust API is the main gate; this is a second line of defence.
create function is_member(org uuid) returns boolean
language sql stable security definer set search_path = public as $$
  select exists (
    select 1 from org_members
    where org_id = org and user_id = auth.uid() and status = 'active'
  )
$$;

create function has_role(org uuid, roles text[]) returns boolean
language sql stable security definer set search_path = public as $$
  select exists (
    select 1 from org_members
    where org_id = org and user_id = auth.uid() and status = 'active' and role::text = any (roles)
  )
$$;

-- Tables everyone in the org can read, and owner/admin/marketer can change.
do $$
declare t text;
begin
  foreach t in array array[
    'wa_accounts', 'custom_fields', 'audiences', 'audience_members', 'suppression', 'imports',
    'campaigns', 'campaign_recipients', 'message_templates', 'automations', 'automation_runs',
    'phone_numbers', 'agents', 'audio_clips', 'quick_replies', 'consents'
  ] loop
    execute format('alter table %I enable row level security', t);
    execute format('create policy %I on %I for select using (is_member(org_id))', t || '_read', t);
    execute format(
      'create policy %I on %I for all using (has_role(org_id, array[''owner'',''admin'',''marketer''])) with check (has_role(org_id, array[''owner'',''admin'',''marketer'']))',
      t || '_write', t);
  end loop;
end $$;

-- Tables the agent role also works in (inbox, contacts, calls).
do $$
declare t text;
begin
  foreach t in array array['contacts', 'conversations', 'messages', 'notes', 'calls'] loop
    execute format('alter table %I enable row level security', t);
    execute format('create policy %I on %I for select using (is_member(org_id))', t || '_read', t);
    execute format(
      'create policy %I on %I for all using (has_role(org_id, array[''owner'',''admin'',''marketer'',''agent''])) with check (has_role(org_id, array[''owner'',''admin'',''marketer'',''agent'']))',
      t || '_write', t);
  end loop;
end $$;

-- Owner/admin only.
do $$
declare t text;
begin
  foreach t in array array['credit_ledger', 'credit_holds', 'payments', 'compliance_profiles', 'audit_log'] loop
    execute format('alter table %I enable row level security', t);
    execute format('create policy %I on %I for select using (has_role(org_id, array[''owner'',''admin'']))', t || '_read', t);
  end loop;
end $$;
create policy compliance_profiles_write on compliance_profiles for all
  using (has_role(org_id, array['owner', 'admin'])) with check (has_role(org_id, array['owner', 'admin']));

-- Orgs and membership.
alter table orgs enable row level security;
create policy orgs_read on orgs for select using (is_member(id));
create policy orgs_update on orgs for update using (has_role(id, array['owner', 'admin']));

alter table org_members enable row level security;
create policy org_members_read on org_members for select using (is_member(org_id));
create policy org_members_write on org_members for all
  using (has_role(org_id, array['owner', 'admin'])) with check (has_role(org_id, array['owner', 'admin']));

alter table invites enable row level security;
create policy invites_read on invites for select using (has_role(org_id, array['owner', 'admin']));

-- Voices: global rows (org_id null) are visible to all signed-in users.
alter table voices enable row level security;
create policy voices_read on voices for select using (org_id is null or is_member(org_id));
create policy voices_write on voices for all
  using (org_id is not null and has_role(org_id, array['owner', 'admin', 'marketer']));

-- Secrets and internal tables: RLS on, no policies, so only the service role can touch them.
alter table org_keys enable row level security;
alter table provider_keys enable row level security;
alter table wa_sessions enable row level security;
alter table wa_daily_counters enable row level security;
alter table tts_cache enable row level security;
alter table rates enable row level security;
create policy rates_read on rates for select using (true);
