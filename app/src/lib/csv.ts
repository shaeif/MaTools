// CSV files for Excel: UTF-8 with a byte order mark, CRLF lines.

/** Tells Excel the file is UTF-8. */
const BOM = String.fromCharCode(0xfeff);

/** The lines (the first one the column names) as a CSV file. */
export function csv(lines: string[][]): string {
  const text = lines.map((line) => line.map(csvField).join(','));
  return `${BOM}${text.join('\r\n')}\r\n`;
}

/** Quoted when needed; text a spreadsheet would run as a formula is defused. */
function csvField(value: string): string {
  const number = /^-?\d+([.,]\d+)?$/.test(value);
  const safe = /^[=+\-@\t\r]/.test(value) && !number ? `'${value}` : value;
  return /[",\r\n]/.test(safe) ? `"${safe.replace(/"/g, '""')}"` : safe;
}

/** `<prefix>-2026-12-04-0631.csv`, from the local time `at`. */
export function csvName(prefix: string, at: Date): string {
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${prefix}-${at.getFullYear()}-${pad(at.getMonth() + 1)}-${pad(at.getDate())}-${pad(at.getHours())}${pad(at.getMinutes())}.csv`;
}
