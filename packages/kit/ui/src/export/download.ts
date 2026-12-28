// SPDX-License-Identifier: Apache-2.0
const addressLifetime = 1000;

/** Saves `data` as a file on the person's device. */
export function downloadFile(fileName: string, data: string, mediaType: string): void {
  const address = URL.createObjectURL(new Blob([data], { type: mediaType }));
  const link = document.createElement('a');
  link.href = address;
  link.download = fileName;
  link.click();
  // The browser reads the file after the click, so its address has to live a moment longer.
  setTimeout(() => URL.revokeObjectURL(address), addressLifetime);
}
