-- WhatsApp connection handshake between the API and the wa-engine service.
-- The API asks for a connection or logout; the engine does it and writes the QR code back.
alter table wa_accounts
  add column if not exists qr_code text,
  add column if not exists qr_expires_at timestamptz,
  add column if not exists connect_requested_at timestamptz,
  add column if not exists logout_requested_at timestamptz;
