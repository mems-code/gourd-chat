import type { ServerStatus } from "@/lib/ipc";

/**
 * 额度换算成显示金额（设计文档 10）。逐行对照 new-api 网页前端
 * web/src/lib/format.ts 的 formatQuota 和 web/src/lib/currency.ts，保证两边显示一致：
 * 只看 quota_display_type（USD、CNY、TOKENS、CUSTOM），display_in_currency 网页端也不用。
 */
const DIGITS_LARGE = 2;
const DIGITS_SMALL = 4;

const positive = (v: number | undefined, fallback: number) => (v && v > 0 ? v : fallback);

function digitsFor(value: number) {
  return Math.abs(value) >= 1 ? DIGITS_LARGE : DIGITS_SMALL;
}

function removeTrailingZeros(s: string) {
  if (!s.includes(".")) return s;
  return s.replace(/(\.[0-9]*?)0+$/, "$1").replace(/\.$/, "");
}

/** 不到最小精度的非零值显示成最小精度，避免显示 0 */
function adjustForMinimum(value: number, digits: number) {
  if (value === 0) return value;
  const threshold = Math.pow(10, -digits);
  return Math.abs(value) < threshold ? (value > 0 ? threshold : -threshold) : value;
}

export function formatQuota(quota: number, status: ServerStatus | null): string {
  if (!Number.isFinite(quota)) return "-";
  const quotaPerUnit = positive(status?.quota_per_unit, 500000);
  const usd = quota / quotaPerUnit;

  switch (status?.quota_display_type) {
    case "TOKENS": {
      const tokens = usd * quotaPerUnit;
      if (Math.abs(tokens) >= 1000) return `${removeTrailingZeros((tokens / 1000).toFixed(1))}k`;
      return removeTrailingZeros(tokens.toFixed(Math.abs(tokens) >= 1 ? 0 : DIGITS_SMALL));
    }
    case "CUSTOM": {
      const symbol = status.custom_currency_symbol?.trim() || "¤";
      const value = usd * positive(status.custom_currency_exchange_rate, 1);
      const digits = digitsFor(value);
      const text = new Intl.NumberFormat(undefined, { minimumFractionDigits: 0, maximumFractionDigits: digits }).format(
        adjustForMinimum(value, digits),
      );
      return `${symbol} ${text}`;
    }
    case "CNY":
      return currency(usd * positive(status.usd_exchange_rate, 1), "CNY");
    default:
      return currency(usd, "USD");
  }
}

function currency(value: number, code: string) {
  const digits = digitsFor(value);
  return new Intl.NumberFormat(undefined, {
    style: "currency",
    currency: code,
    currencyDisplay: "narrowSymbol",
    minimumFractionDigits: 0,
    maximumFractionDigits: digits,
  }).format(adjustForMinimum(value, digits));
}
