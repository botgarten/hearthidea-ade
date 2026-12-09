/** Subsequence match score (higher is better, 0 = no match); prefers word starts and contiguous runs. */
export function score(query: string, text: string): number {
  const q = query.toLowerCase();
  const s = text.toLowerCase();
  if (!q) return 1;
  let qi = 0, total = 0, run = 0;
  for (let i = 0; i < s.length && qi < q.length; i++) {
    if (s[i] === q[qi]) {
      const start = i === 0 || /[\s/._-]/.test(s[i - 1]) || (text[i] >= "A" && text[i] <= "Z");
      run++;
      total += 1 + run + (start ? 4 : 0);
      qi++;
    } else run = 0;
  }
  if (qi < q.length) return 0;
  return total + (s.startsWith(q) ? 10 : 0) - s.length * 0.01;
}
