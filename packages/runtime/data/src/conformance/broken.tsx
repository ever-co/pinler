// SPDX-License-Identifier: Apache-2.0
// Layers broken on purpose, each in one habit the screens relied on. The case of that habit must fail against it, which
// shows the case can tell the defect apart, beside the empty layer that shows no case passes by doing nothing.
import { createSignal } from 'solid-js';
import type { DataLayer, Pause, Query, QuerySettings } from '../contract.ts';

export interface BrokenLayer {
  layer: DataLayer;
  /** The cases that must fail against it. */
  cases: readonly string[];
}

/** Shows whatever answer came last, also the late answer of a call that was ended. */
function lateAnswerShown(layer: DataLayer): DataLayer {
  function query<Data>(settings: () => QuerySettings<Data>): Query<Data> {
    const [last, setLast] = createSignal<{ answer: Data }>();
    const remembering = () => {
      const given = settings();
      const read = async (signal: AbortSignal) => {
        const answer = await given.read(signal);
        setLast({ answer });
        return answer;
      };
      return { ...given, read };
    };
    const result = layer.query(remembering);
    const data = () => {
      const remembered = last();
      if (remembered) return remembered.answer;
      return result.data();
    };
    return { ...result, data };
  }
  return { ...layer, query };
}

/** Keeps the freshness of the scope, whatever the screen asks for. */
function ownFreshnessIgnored(layer: DataLayer): DataLayer {
  function query<Data>(settings: () => QuerySettings<Data>): Query<Data> {
    return layer.query(() => ({ ...settings(), freshFor: undefined }));
  }
  return { ...layer, query };
}

/** Stops polling after a failed read, whatever pause the screen gave. */
function pollStoppedOnError(layer: DataLayer): DataLayer {
  function query<Data>(settings: () => QuerySettings<Data>): Query<Data> {
    const stopping = () => {
      const given = settings();
      const pause = given.poll;
      if (pause === undefined) return given;
      const poll = (data: Data | undefined, error: unknown): Pause => {
        if (error) return false;
        if (typeof pause === 'function') return pause(data, error);
        return pause;
      };
      return { ...given, poll };
    };
    return layer.query(stopping);
  }
  return { ...layer, query };
}

/** The broken variants of a working layer, each with the cases that must catch it. */
export function brokenLayers(layer: DataLayer): BrokenLayer[] {
  return [
    {
      layer: lateAnswerShown(layer),
      cases: [
        'moving to another key ends the call of the key before, whose late answer never shows (workspace.tsx:319)',
        'invalidating while a read is under way ends that read and reads anew (content-publishing.tsx:238-245)',
      ],
    },
    {
      layer: ownFreshnessIgnored(layer),
      cases: ['a screen may name its own freshness (dashboard.tsx:56 reads every time, workspace-switcher.tsx:13 keeps 60 s)'],
    },
    {
      layer: pollStoppedOnError(layer),
      cases: [
        'a fixed pause goes on after a failed read, and the next answer shows (alerts.tsx:56)',
        'a pause chosen from the data alone gets the kept data with the error, and goes on (content.tsx:50-53)',
      ],
    },
  ];
}
