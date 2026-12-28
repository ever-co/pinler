// SPDX-License-Identifier: Apache-2.0

/** The page of the old frame when the workspace cannot be read: one card in the middle of the screen. */
export default function ErrorGroup() {
  return (
    <div class="center-page" data-kit-gallery>
      <section class="panel">
        <h1>Workspace unavailable</h1>
        <p>Reload this view to try again.</p>
        <button type="button" onClick={() => window.location.reload()}>
          Reload view
        </button>
      </section>
    </div>
  );
}
