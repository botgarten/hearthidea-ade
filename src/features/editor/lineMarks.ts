export type MarkKind = "added" | "modified" | "deleted";

/** Line-level diff (LCS) → added / modified / deleted markers in the new text. */
export function lineMarks(base: string, text: string): { line: number; kind: MarkKind }[] {
  const a = base.split("\n");
  const b = text.split("\n");
  if (a.length * b.length > 4_000_000) return [];
  let start = 0;
  while (start < a.length && start < b.length && a[start] === b[start]) start++;
  let endA = a.length, endB = b.length;
  while (endA > start && endB > start && a[endA - 1] === b[endB - 1]) { endA--; endB--; }
  const A = a.slice(start, endA), B = b.slice(start, endB);
  const n = A.length, m = B.length;
  const dp: Uint32Array[] = Array.from({ length: n + 1 }, () => new Uint32Array(m + 1));
  for (let i = n - 1; i >= 0; i--) for (let j = m - 1; j >= 0; j--) dp[i][j] = A[i] === B[j] ? dp[i + 1][j + 1] + 1 : Math.max(dp[i + 1][j], dp[i][j + 1]);
  const marks: { line: number; kind: MarkKind }[] = [];
  let i = 0, j = 0, del = 0;
  let added: number[] = [];
  const flush = () => {
    if (!added.length && del) marks.push({ line: Math.max(1, start + j), kind: "deleted" });
    added.forEach((line, k) => marks.push({ line: start + line + 1, kind: k < del ? "modified" : "added" }));
    del = 0;
    added = [];
  };
  while (i < n || j < m) {
    if (i < n && j < m && A[i] === B[j]) {
      flush();
      i++;
      j++;
    } else if (j >= m || (i < n && dp[i + 1][j] >= dp[i][j + 1])) {
      del++;
      i++;
    } else {
      added.push(j);
      j++;
    }
  }
  flush();
  return marks;
}
