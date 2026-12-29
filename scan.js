// Kamera: ambil gambar beberapa kali per detik, dan serahkan ke pembaca QR di WASM.

import { scan_qr } from "./wasm/clip_web.js";

const WIDTH = 640; // Cukup untuk QR yang memenuhi separuh layar, dan tetap cepat di ponsel lama.

/** Mulai memindai ke elemen `video`. Mengembalikan fungsi untuk menghentikannya. */
export async function startScan(video, onFound) {
  const stream = await navigator.mediaDevices.getUserMedia({ video: { facingMode: "environment" }, audio: false });
  video.srcObject = stream;
  await video.play();
  const canvas = document.createElement("canvas");
  const context = canvas.getContext("2d", { willReadFrequently: true });

  let running = true;
  const stop = () => {
    running = false;
    stream.getTracks().forEach((track) => track.stop());
    video.srcObject = null;
  };
  const look = () => {
    if (!running) return;
    if (video.videoWidth) {
      canvas.width = WIDTH;
      canvas.height = Math.round((WIDTH * video.videoHeight) / video.videoWidth);
      context.drawImage(video, 0, 0, canvas.width, canvas.height);
      const { data } = context.getImageData(0, 0, canvas.width, canvas.height);
      const text = scan_qr(canvas.width, canvas.height, new Uint8Array(data.buffer));
      if (text) {
        stop();
        onFound(text);
        return;
      }
    }
    setTimeout(look, 150);
  };
  look();
  return stop;
}
