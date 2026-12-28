export function SourceDownload() {
  if (process.env.NEXT_PUBLIC_PINLER_SOURCE_OFFER !== '1') return null;
  return (
    <a className="source-download" href="/source/ever-pinler-source.tar.gz" download>
      Download source code
    </a>
  );
}
