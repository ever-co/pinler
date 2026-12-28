// Outbound sends wait a minute, five minutes, half an hour, two hours and twelve hours between attempts,
// then stop after the sixth.
export const maxAttempts = 6;
const retryDelays = [60_000, 5 * 60_000, 30 * 60_000, 2 * 3_600_000, 12 * 3_600_000];

// A send left running this long is claimed again.
export const sendingLease = 2 * 60_000;

// When to try again after a failed attempt, or null once the attempts are used up.
export function nextAttemptAt(attempts: number, now = Date.now()) {
  if (attempts >= maxAttempts) return null;
  return new Date(now + retryDelays[attempts - 1]!);
}
