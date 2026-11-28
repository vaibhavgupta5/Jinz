-- Phone calls through Edesy: caller numbers, uploaded audio, one-way call campaigns.
alter table phone_numbers drop constraint if exists phone_numbers_carrier_check;
alter table phone_numbers add constraint phone_numbers_carrier_check check (carrier in ('plivo', 'exotel', 'edesy'));
alter table phone_numbers add column if not exists label text;

alter table audio_clips add column if not exists content_type text;
alter table audio_clips add column if not exists bytes int;

alter table calls add column if not exists error text;
create index if not exists calls_campaign_idx on calls (campaign_id, status);
