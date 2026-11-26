-- Placeholder prices. Set real ones before launch (SPEC §19).
insert into rates (key, unit, price_paise) values ('wa.message', 'message', 10)
on conflict do nothing;
