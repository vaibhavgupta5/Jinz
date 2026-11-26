-- Run after prelude + migrations. Fails loudly (raise exception) when isolation is broken.
\set ON_ERROR_STOP on
insert into auth.users (id, email) values
  ('00000000-0000-0000-0000-00000000000a', 'a@x.com'),
  ('00000000-0000-0000-0000-00000000000b', 'b@x.com'),
  ('00000000-0000-0000-0000-00000000000c', 'agent@x.com');
insert into orgs (id, name) values
  ('11111111-1111-1111-1111-111111111111', 'Org A'),
  ('22222222-2222-2222-2222-222222222222', 'Org B');
insert into org_members (org_id, user_id, role) values
  ('11111111-1111-1111-1111-111111111111', '00000000-0000-0000-0000-00000000000a', 'owner'),
  ('22222222-2222-2222-2222-222222222222', '00000000-0000-0000-0000-00000000000b', 'owner'),
  ('11111111-1111-1111-1111-111111111111', '00000000-0000-0000-0000-00000000000c', 'agent');
insert into contacts (org_id, name, phone_e164) values
  ('11111111-1111-1111-1111-111111111111', 'A contact', '+919876543210'),
  ('22222222-2222-2222-2222-222222222222', 'B contact', '+919876543211');
insert into campaigns (org_id, name, goal) values
  ('11111111-1111-1111-1111-111111111111', 'A campaign', 'wa_broadcast'),
  ('22222222-2222-2222-2222-222222222222', 'B campaign', 'wa_broadcast');
insert into provider_keys (org_id, provider, ciphertext, nonce, last4) values
  ('11111111-1111-1111-1111-111111111111', 'gemini', '\x00', '\x00', 'abcd');
insert into wa_accounts (id, org_id) values
  ('33333333-3333-3333-3333-333333333333', '11111111-1111-1111-1111-111111111111');
insert into wa_sessions (wa_account_id, ciphertext, nonce) values
  ('33333333-3333-3333-3333-333333333333', '\x00', '\x00');

grant usage on schema public, auth to authenticated;
grant select, insert, update, delete on all tables in schema public to authenticated;
grant execute on all functions in schema public to authenticated;

set role authenticated;

-- User A sees only Org A rows.
select set_config('request.jwt.claim.sub', '00000000-0000-0000-0000-00000000000a', false);
do $$ declare n int; begin
  select count(*) into n from contacts;
  if n <> 1 then raise exception 'A should see 1 contact, saw %', n; end if;
  select count(*) into n from campaigns where name = 'B campaign';
  if n <> 0 then raise exception 'A can see B campaign'; end if;
  select count(*) into n from orgs;
  if n <> 1 then raise exception 'A should see 1 org, saw %', n; end if;
end $$;

-- Secrets are never readable.
do $$ declare n int; begin
  select count(*) into n from provider_keys;
  if n <> 0 then raise exception 'provider_keys readable by authenticated'; end if;
  select count(*) into n from wa_sessions;
  if n <> 0 then raise exception 'wa_sessions readable by authenticated'; end if;
end $$;

-- A cannot write into Org B.
do $$ begin
  begin
    insert into contacts (org_id, name, phone_e164) values
      ('22222222-2222-2222-2222-222222222222', 'sneaky', '+919876543299');
    raise exception 'A inserted into Org B';
  exception when insufficient_privilege or others then
    if sqlerrm like 'A inserted%' then raise; end if;
  end;
end $$;

-- Agent role: can read campaigns and work contacts, cannot change campaigns or roles.
select set_config('request.jwt.claim.sub', '00000000-0000-0000-0000-00000000000c', false);
do $$ declare n int; begin
  select count(*) into n from campaigns;
  if n <> 1 then raise exception 'agent should read org campaigns, saw %', n; end if;
  update contacts set name = 'edited by agent' where org_id = '11111111-1111-1111-1111-111111111111';
  get diagnostics n = row_count;
  if n <> 1 then raise exception 'agent should edit contacts'; end if;
  update campaigns set name = 'hacked' where org_id = '11111111-1111-1111-1111-111111111111';
  get diagnostics n = row_count;
  if n <> 0 then raise exception 'agent changed a campaign'; end if;
  update org_members set role = 'owner' where user_id = '00000000-0000-0000-0000-00000000000c';
  get diagnostics n = row_count;
  if n <> 0 then raise exception 'agent changed own role'; end if;
end $$;

-- Nobody signed in sees nothing.
select set_config('request.jwt.claim.sub', '', false);
do $$ declare n int; begin
  select count(*) into n from contacts;
  if n <> 0 then raise exception 'anonymous saw % contacts', n; end if;
end $$;

reset role;
\echo RLS TESTS PASSED
