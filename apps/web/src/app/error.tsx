'use client';
export default function ErrorPage({ reset }: { reset: () => void }) {
  return (
    <main className="center-page">
      <section className="panel">
        <h1>Workspace unavailable</h1>
        <p>Reload this view to try again.</p>
        <button onClick={reset}>Reload view</button>
      </section>
    </main>
  );
}
