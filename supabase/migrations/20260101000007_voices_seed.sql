-- Browser speech is the only built-in voice: it is for previews in the browser and is never used on live calls.
-- Sarvam and free server voices are added once those engines are connected and their voice lists verified.
insert into voices (org_id, engine, external_voice_id, name, language, is_default)
select null, 'browser', 'browser-default', 'Browser voice (preview only)', 'en', true
where not exists (select 1 from voices where engine = 'browser' and org_id is null);
