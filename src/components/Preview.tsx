import { useEffect, useRef, useState } from 'react';
import { Highlight, themes } from 'prism-react-renderer';
import { asError, ipc } from '../ipc';
import { grammar, hexRows, kindOf, type HexRow } from '../lib/files';
import { bytes } from '../lib/format';
import { useApp } from '../store';
import type { FileEntry } from '../types';

const HIGHLIGHT_LIMIT = 200 * 1024;
const TEXT_LIMIT = 2 * 1024 * 1024;
const HEX_LIMIT = 4096;

/** Shows a file without writing it anywhere. Media is decrypted piece by piece as it plays. */
export function Preview({ id, file }: { id: string; file: FileEntry }) {
  const base = useApp((s) => s.about?.mediaBase ?? '');
  const kind = kindOf(file.name);
  const src = base + file.token;
  if (file.size === 0) return <Message title="This file is empty" />;
  // Keyed, so one file's failure or position never shows on another.
  if (kind === 'image') return <Picture key={file.id} src={src} file={file} />;
  if (kind === 'video' || kind === 'audio') return <Player key={file.id} src={src} file={file} kind={kind} />;
  if (kind === 'pdf') return <Pdf key={file.id} id={id} file={file} />;
  return <Bytes key={file.id} id={id} file={file} text={kind === 'text'} />;
}

function Message({ title, text }: { title: string; text?: string }) {
  return (
    <div className="empty" role="status">
      <b>{title}</b>
      {text && <p className="dim">{text}</p>}
    </div>
  );
}

function Picture({ src, file }: { src: string; file: FileEntry }) {
  const [state, setState] = useState<'loading' | 'ready' | 'failed'>('loading');
  if (state === 'failed') {
    return <Message title="This picture can’t be shown" text="It may be damaged, or a type this device doesn’t support. You can still save a copy." />;
  }
  // Only ever in an <img>, where a drawing can't run scripts or load anything.
  return <img className="picture" src={src} alt={file.name} aria-busy={state === 'loading'} onLoad={() => setState('ready')} onError={() => setState('failed')} />;
}

function Player({ src, file, kind }: { src: string; file: FileEntry; kind: 'video' | 'audio' }) {
  const linux = useApp((s) => s.about?.platform === 'linux');
  const [failed, setFailed] = useState(false);
  const ref = useRef<HTMLVideoElement & HTMLAudioElement>(null);
  const touched = useRef(0);
  useEffect(() => {
    const player = ref.current;
    // Drop the connection and buffers now, not whenever memory is collected.
    return () => {
      player?.pause();
      player?.removeAttribute('src');
      player?.load();
    };
  }, []);
  if (failed) {
    return (
      <Message
        title={`This ${kind} can’t be played here`}
        text={
          linux
            ? 'Linux may be missing the codecs. Install your system’s GStreamer “good” and “libav” plugins, then reopen Cryptainer. You can still save a copy.'
            : 'It may be damaged, or a type this device doesn’t support. You can still save a copy.'
        }
      />
    );
  }
  const props = {
    ref,
    src,
    controls: true,
    // Keeps the browser from downloading ahead to disk or memory.
    preload: 'metadata',
    onError: () => setFailed(true),
    onTimeUpdate: () => {
      // Watching counts as using the app, so it doesn't lock mid-film.
      if (Date.now() - touched.current > 10_000) {
        touched.current = Date.now();
        ipc.touch().catch(console.error);
      }
    },
    'aria-label': file.name,
  } as const;
  return kind === 'video' ? <video {...props} playsInline /> : <div className="sound"><audio {...props} /></div>;
}

function Bytes({ id, file, text }: { id: string; file: FileEntry; text: boolean }) {
  const [data, setData] = useState<Uint8Array | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let stale = false;
    ipc.read(id, file.id, 0, text ? TEXT_LIMIT : HEX_LIMIT).then(
      (d) => !stale && setData(new Uint8Array(d)),
      (e) => !stale && setError(asError(e).message),
    );
    return () => {
      stale = true;
    };
  }, [id, file.id, text]);
  if (error) return <Message title="This file can’t be shown" text={error} />;
  if (!data) return <Message title="Opening…" />;
  const more = file.size - data.length;
  return (
    <div className="bytes">
      {text ? <Text name={file.name} data={data} /> : <Hex rows={hexRows(data)} />}
      {more > 0 && <p className="dim">{bytes(more)} more not shown. Save a copy to see the whole file.</p>}
    </div>
  );
}

function Hex({ rows }: { rows: HexRow[] }) {
  return (
    <pre className="hex" tabIndex={0} aria-label="File contents as bytes">
      {rows.map((r) => (
        <div key={r.offset}>
          <span className="dim">{r.offset}</span>  {r.hex}  <span>{r.text}</span>
        </div>
      ))}
    </pre>
  );
}

function Text({ name, data }: { name: string; data: Uint8Array }) {
  const code = decode(data);
  const language = data.length <= HIGHLIGHT_LIMIT ? grammar(name) : null;
  const light = document.documentElement.style.colorScheme === 'light';
  if (!language) {
    return (
      <pre className="code" tabIndex={0}>
        {code}
      </pre>
    );
  }
  return (
    <Highlight code={code.replace(/\n$/, '')} language={language} theme={light ? themes.github : themes.vsDark}>
      {({ tokens, getLineProps, getTokenProps }) => (
        <pre className="code numbered" tabIndex={0}>
          {tokens.map((line, i) => (
            <div key={i} {...getLineProps({ line })}>
              {line.map((token, j) => (
                <span key={j} {...getTokenProps({ token })} />
              ))}
            </div>
          ))}
        </pre>
      )}
    </Highlight>
  );
}

function decode(data: Uint8Array): string {
  const [a, b] = data;
  const type = a === 0xff && b === 0xfe ? 'utf-16le' : a === 0xfe && b === 0xff ? 'utf-16be' : 'utf-8';
  return new TextDecoder(type).decode(data);
}

function Pdf({ id, file }: { id: string; file: FileEntry }) {
  const box = useRef<HTMLDivElement>(null);
  const [state, setState] = useState<{ pages: number } | { error: string } | null>(null);
  useEffect(() => {
    let close = () => {};
    let gone = false;
    import('../lib/pdf')
      .then(({ showPdf }) => {
        if (gone || !box.current) return;
        close = showPdf(box.current, file.size, (at, len) => ipc.read(id, file.id, at, len), (result) => !gone && setState(result));
      })
      .catch((e) => !gone && setState({ error: asError(e).message }));
    return () => {
      gone = true;
      close();
    };
  }, [id, file.id, file.size]);
  if (state && 'error' in state) return <Message title="This PDF can’t be shown" text={state.error} />;
  return <div className="pdf" ref={box} tabIndex={0} aria-label={file.name} aria-busy={!state} />;
}
