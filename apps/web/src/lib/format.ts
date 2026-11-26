// Display helpers. Money is stored in paise; times are shown in IST.

export function formatPaise(paise: number): string {
  const neg = paise < 0;
  const abs = Math.abs(paise);
  const rupees = Math.floor(abs / 100);
  const rest = abs % 100;
  const grouped = new Intl.NumberFormat("en-IN").format(rupees);
  const body = rest === 0 ? grouped : `${grouped}.${String(rest).padStart(2, "0")}`;
  return `${neg ? "-" : ""}₹${body}`;
}

export function formatNumber(n: number): string {
  return new Intl.NumberFormat("en-IN").format(n);
}

export function formatDuration(totalSeconds: number): string {
  const s = Math.max(0, Math.round(totalSeconds));
  const m = Math.floor(s / 60);
  const r = s % 60;
  return `${m}:${String(r).padStart(2, "0")}`;
}

/** "+919876543210" -> "+91 98•••••210" */
export function maskPhone(e164: string): string {
  if (e164.startsWith("+91") && e164.length === 13) {
    return `+91 ${e164.slice(3, 5)}•••••${e164.slice(10)}`;
  }
  return e164.length > 6 ? `${e164.slice(0, 3)}•••${e164.slice(-3)}` : "•••";
}

export function formatIST(date: Date | string): string {
  return new Intl.DateTimeFormat("en-IN", {
    timeZone: "Asia/Kolkata",
    day: "numeric",
    month: "short",
    hour: "numeric",
    minute: "2-digit",
    hour12: true,
  }).format(new Date(date));
}
