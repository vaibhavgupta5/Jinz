-- Which incoming chats a number brings into Inbox: only people already in Contacts or messaged from here ('known'),
-- or everyone ('all'). Default is 'known' so personal chats stay out.
alter table wa_accounts add column if not exists inbox_scope text not null default 'known' check (inbox_scope in ('known', 'all'));
