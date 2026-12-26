// Images for a chat message, from the clipboard, a drop or the file picker.
import type { ChatImage } from "../../lib/ipc";
import { t } from "../../lib/i18n";

const TYPES = ["image/png", "image/jpeg", "image/gif", "image/webp"];
const MAX = 5_000_000;
/** More doesn't help the models; they scale larger images down themselves. */
const EDGE = 2000;

export function imageFiles(data: DataTransfer | null): File[] {
  return [...(data?.files ?? [])].filter((f) => f.type.startsWith("image/"));
}

const base64 = (b: Blob) => new Promise<string>((resolve, reject) => {
  const r = new FileReader();
  r.onload = () => resolve(String(r.result).split(",")[1] ?? "");
  r.onerror = () => reject(r.error);
  r.readAsDataURL(b);
});

/** Reads an image; large ones and other formats (HEIC, TIFF) are redrawn as PNG or JPEG. */
export async function readImage(file: File): Promise<ChatImage> {
  const bitmap = await createImageBitmap(file).catch(() => null);
  if (!bitmap) throw new Error(t("This image format can't be read."));
  const scale = Math.min(1, EDGE / Math.max(bitmap.width, bitmap.height));
  if (scale === 1 && TYPES.includes(file.type) && file.size <= MAX) return { mimeType: file.type, data: await base64(file) };
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.round(bitmap.width * scale));
  canvas.height = Math.max(1, Math.round(bitmap.height * scale));
  canvas.getContext("2d")!.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
  for (const type of ["image/png", "image/jpeg"]) {
    const blob = await new Promise<Blob | null>((r) => canvas.toBlob(r, type, 0.88));
    if (blob && blob.size <= MAX) return { mimeType: type, data: await base64(blob) };
  }
  throw new Error(t("An image may have at most 5 MB."));
}
