export interface ImageSize {
  width: number;
  height: number;
}

const pngSignature = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
const pngHeaderType = [0x49, 0x48, 0x44, 0x52];
const pngHeaderTypeOffset = 12;
const pngWidthOffset = 16;
const pngHeaderEnd = 24;

const jpegSignature = [0xff, 0xd8, 0xff];
const jpegFirstMarkerOffset = 2;
const jpegMarkerPrefix = 0xff;
const jpegStuffedByte = 0x00;
const jpegTemporaryMarker = 0x01;
const jpegFirstRestart = 0xd0;
const jpegStartOfImage = 0xd8;
const jpegEndOfImage = 0xd9;
const jpegStartOfScan = 0xda;
const jpegLengthBytes = 2;
const jpegFrameSizeEnd = 7;
const jpegNonFrameMarkers = [0xc4, 0xc8, 0xcc];

const matchesAt = (bytes: Uint8Array, offset: number, expected: number[]) =>
  expected.every((byte, index) => bytes[offset + index] === byte);

const viewOf = (bytes: Uint8Array) =>
  new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);

const isPng = (bytes: Uint8Array) => matchesAt(bytes, 0, pngSignature);
const isJpeg = (bytes: Uint8Array) => matchesAt(bytes, 0, jpegSignature);

const isJpegFrame = (marker: number) =>
  marker >= 0xc0 && marker <= 0xcf && !jpegNonFrameMarkers.includes(marker);

const isJpegStandalone = (marker: number) =>
  marker === jpegTemporaryMarker || (marker >= jpegFirstRestart && marker <= jpegStartOfImage);

const endsJpegHeaders = (marker: number) =>
  marker === jpegStuffedByte || marker === jpegEndOfImage || marker === jpegStartOfScan;

function readPngSize(bytes: Uint8Array): ImageSize | null {
  if (bytes.length < pngHeaderEnd || !matchesAt(bytes, pngHeaderTypeOffset, pngHeaderType))
    return null;
  const view = viewOf(bytes);
  return { width: view.getUint32(pngWidthOffset), height: view.getUint32(pngWidthOffset + 4) };
}

function readJpegSize(bytes: Uint8Array): ImageSize | null {
  const view = viewOf(bytes);
  let offset = jpegFirstMarkerOffset;
  while (bytes[offset] === jpegMarkerPrefix) {
    while (bytes[offset] === jpegMarkerPrefix) offset++;
    const marker = bytes[offset];
    const segment = offset + 1;
    if (isJpegStandalone(marker)) {
      offset = segment;
      continue;
    }
    if (endsJpegHeaders(marker) || segment + jpegLengthBytes > bytes.length) return null;
    const length = view.getUint16(segment);
    if (length < jpegLengthBytes || segment + length > bytes.length) return null;
    if (isJpegFrame(marker))
      return length < jpegFrameSizeEnd
        ? null
        : { width: view.getUint16(segment + 5), height: view.getUint16(segment + 3) };
    offset = segment + length;
  }
  return null;
}

export const hasImageSignature = (bytes: Uint8Array) => isPng(bytes) || isJpeg(bytes);

export function readImageSize(bytes: Uint8Array): ImageSize | null {
  if (isPng(bytes)) return readPngSize(bytes);
  return isJpeg(bytes) ? readJpegSize(bytes) : null;
}
