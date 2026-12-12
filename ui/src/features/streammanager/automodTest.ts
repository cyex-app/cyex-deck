// V114-15 The AutoMod test box: what Twitch's answer says, and when a message can be checked.

export const MAX_TEST_CHARS = 500;

/** The line for Twitch's answer: `true` when AutoMod lets the message through. */
export function verdictText(permitted: boolean): string {
  return permitted ? 'AutoMod lets this through.' : 'AutoMod would hold this.';
}

/** Whether `text` is something to ask about. */
export function testable(text: string): boolean {
  const n = [...text.trim()].length;
  return n > 0 && n <= MAX_TEST_CHARS;
}
