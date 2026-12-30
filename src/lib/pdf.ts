import { getDocument, GlobalWorkerOptions, PDFDataRangeTransport, type PDFDocumentProxy, type RenderTask } from 'pdfjs-dist/legacy/build/pdf.mjs';
// The legacy build, because phones and Linux often have an older web view.
import worker from 'pdfjs-dist/legacy/build/pdf.worker.min.mjs?url';

GlobalWorkerOptions.workerSrc = worker;

type Read = (at: number, len: number) => Promise<ArrayBuffer>;
type Result = { pages: number } | { error: string };

/**
 * Draw a PDF onto canvases. Reads only the parts it needs and draws only the
 * pages near the view. Nothing in the file can run, link out or load anything.
 */
export function showPdf(box: HTMLElement, size: number, read: Read, done: (result: Result) => void): () => void {
  let closed = false;
  const fail = (e: unknown) => {
    if (closed) return;
    const name = e instanceof Error ? e.name : '';
    done({ error: name === 'PasswordException' ? 'It has its own password. Save a copy to open it elsewhere.' : 'It may be damaged.' });
  };
  const range = new PDFDataRangeTransport(size, null);
  range.requestDataRange = (begin, end) => {
    read(begin, end - begin).then((data) => !closed && range.onDataRange(begin, new Uint8Array(data)), fail);
  };
  const task = getDocument({
    range,
    rangeChunkSize: 256 * 1024,
    disableAutoFetch: true,
    disableStream: true,
    enableXfa: false,
    useWasm: false,
    useSystemFonts: true,
    stopAtErrors: false,
  });
  let watcher: IntersectionObserver | undefined;
  task.promise
    .then(async (pdf) => {
      if (closed) return;
      watcher = await layOut(box, pdf, fail);
      if (closed) watcher.disconnect();
      else done({ pages: pdf.numPages });
    })
    .catch(fail);
  return () => {
    closed = true;
    watcher?.disconnect();
    box.replaceChildren();
    task.destroy().catch(console.error);
  };
}

async function layOut(box: HTMLElement, pdf: PDFDocumentProxy, fail: (e: unknown) => void) {
  // Every page starts at the first page's shape and corrects itself when drawn.
  const first = (await pdf.getPage(1)).getViewport({ scale: 1 });
  const drawing = new Map<Element, RenderTask | null>();
  const watcher = new IntersectionObserver(
    (entries) => {
      for (const { target, isIntersecting } of entries) {
        if (isIntersecting && !drawing.has(target)) {
          drawing.set(target, null);
          draw(target as HTMLCanvasElement).catch((e) => {
            if (!(e instanceof Error && e.name === 'RenderingCancelledException')) fail(e);
          });
        } else if (!isIntersecting && drawing.has(target)) {
          // Give the memory back once a page is well out of view.
          drawing.get(target)?.cancel();
          drawing.delete(target);
          (target as HTMLCanvasElement).width = 0;
        }
      }
    },
    { root: box, rootMargin: '100% 0px' },
  );
  async function draw(canvas: HTMLCanvasElement) {
    const page = await pdf.getPage(Number(canvas.dataset.page));
    if (!drawing.has(canvas)) return;
    const natural = page.getViewport({ scale: 1 });
    canvas.style.aspectRatio = `${natural.width} / ${natural.height}`;
    const scale = Math.min((canvas.clientWidth * window.devicePixelRatio) / natural.width, 4096 / natural.height);
    const viewport = page.getViewport({ scale });
    canvas.width = Math.floor(viewport.width);
    canvas.height = Math.floor(viewport.height);
    const task = page.render({ canvas, viewport, annotationMode: 1 });
    drawing.set(canvas, task);
    await task.promise;
  }
  for (let n = 1; n <= pdf.numPages; n++) {
    const canvas = document.createElement('canvas');
    canvas.dataset.page = String(n);
    canvas.width = 0;
    canvas.style.aspectRatio = `${first.width} / ${first.height}`;
    canvas.setAttribute('role', 'img');
    canvas.setAttribute('aria-label', `Page ${n} of ${pdf.numPages}`);
    box.append(canvas);
    watcher.observe(canvas);
  }
  return watcher;
}
