'use client';
import { useState } from 'react';
import { useMutation, useQuery } from '@tanstack/react-query';
import { research } from '../lib/client';
import type { ContentArticle } from '../lib/content';
import {
  altFrom, altMaxLength, coverOptionsPath, coverSearchLabel, creditLine, type ArticleCover, type CoverImage, type CoverOptions,
} from '../lib/covers';
import type { Project } from '../lib/models';
import { ErrorMessage } from './shared';
import styles from './content.module.css';

type Saved = (article: ContentArticle) => Promise<void>;

function CurrentCover({ cover }: { cover: ArticleCover }) {
  return (
    <figure className={styles.coverFigure}>
      <img className={styles.coverImage} src={cover.url} width={cover.width} height={cover.height} alt={cover.alt} />
      <figcaption className="muted">
        {creditLine(cover)}{' '}
        <a className="text-link" href={cover.page} target="_blank" rel="noreferrer">Licence and source</a>
      </figcaption>
    </figure>
  );
}

function ChosenImage({ image, path, revision, onSaved }: {
  image: CoverImage; path: string; revision: number; onSaved: Saved;
}) {
  const [alt, setAlt] = useState(altFrom(image));
  const choose = useMutation({
    mutationFn: () => research<ContentArticle>(path + '/cover', 'PUT', { revision, page: image.page, alt: alt.trim(),
      origin: 'manual' }),
    onSuccess: onSaved
  });
  return (
    <form className={styles.coverChoice} onSubmit={event => {
      event.preventDefault();
      choose.mutate();
    }}>
      <p className="muted">
        {image.title}: {creditLine(image)}{' '}
        <a className="text-link" href={image.page} target="_blank" rel="noreferrer">Licence and source</a>
      </p>
      <label>Alt text <span className="optional">What the photo shows, for people who cannot see it</span>
        <textarea rows={2} required maxLength={altMaxLength} value={alt} onChange={event => setAlt(event.currentTarget.value)} />
      </label>
      <ErrorMessage error={choose.error} />
      <div className="actions">
        <button className="primary" disabled={choose.isPending || !alt.trim()}>
          {choose.isPending ? 'Setting the cover…' : 'Set as cover'}
        </button>
        <span className="muted">A new cover is a new version, so the article needs approval again.</span>
      </div>
    </form>
  );
}

function CoverSearch({ project, article, path, onSaved }: {
  project: Project; article: ContentArticle; path: string; onSaved: Saved;
}) {
  const [words, setWords] = useState('');
  const [chosen, setChosen] = useState<CoverImage | null>(null);
  const options = useQuery({
    queryKey: ['content-cover-options', project.id, article.id, words],
    queryFn: ({ signal }) => research<CoverOptions>(coverOptionsPath(project.id, article.id, words), 'GET', undefined,
      undefined, signal)
  });
  const images = options.data?.images ?? [];
  const nothingFound = options.data !== undefined && images.length === 0;
  return (
    <div className={styles.coverSearch}>
      <form className={styles.coverQuery} onSubmit={event => {
        event.preventDefault();
        const typed = new FormData(event.currentTarget).get('words');
        setChosen(null);
        setWords(String(typed ?? ''));
      }}>
        <label>Words to search for
          <input name="words" maxLength={200} defaultValue={words} placeholder={options.data?.query ?? article.title} />
        </label>
        <button disabled={options.isFetching}>Search</button>
      </form>
      <ErrorMessage error={options.error} />
      {options.isPending && <p role="status">Finding photos…</p>}
      {options.data && (
        <p className="muted">
          Openly licensed photos from Wikimedia Commons for &ldquo;{options.data.query}&rdquo;.
        </p>
      )}
      {nothingFound && <p className="muted">No openly licensed photo matches. Try other words.</p>}
      {images.length > 0 && (
        <ul className={styles.coverGrid}>
          {images.map(image => (
            <li key={image.page}>
              <button type="button" className={styles.coverOption} aria-pressed={chosen?.page === image.page}
                onClick={() => setChosen(image)}>
                <img src={image.url} width={image.width} height={image.height} alt={image.title} loading="lazy" />
              </button>
            </li>
          ))}
        </ul>
      )}
      {chosen && (
        <ChosenImage key={chosen.page} image={chosen} path={path} revision={article.revision} onSaved={onSaved} />
      )}
    </div>
  );
}

// The cover goes out with the article: openly licensed, read again from its source, with the credit its licence asks for.
export function ArticleCoverPanel({ project, article, path, onSaved }: {
  project: Project; article: ContentArticle; path: string; onSaved: Saved;
}) {
  const [searching, setSearching] = useState(false);
  const closeAndSave = async (saved: ContentArticle) => {
    setSearching(false);
    await onSaved(saved);
  };
  const remove = useMutation({
    mutationFn: () => research<ContentArticle>(path + '/cover?revision=' + article.revision, 'DELETE'),
    onSuccess: onSaved
  });
  const cover = article.cover;
  return (
    <div>
      <h3>Cover image</h3>
      {cover && <CurrentCover cover={cover} />}
      {!cover && !searching && <p className="muted">No cover yet. Pick an openly licensed photo to send with the article.</p>}
      <ErrorMessage error={remove.error} />
      <div className="actions">
        <button className="text-button" aria-expanded={searching} onClick={() => setSearching(!searching)}>
          {coverSearchLabel(searching, cover !== null)}
        </button>
        {cover && (
          <button className="text-button" disabled={remove.isPending} onClick={() => remove.mutate()}>
            {remove.isPending ? 'Removing…' : 'Remove the cover'}
          </button>
        )}
      </div>
      {searching && <CoverSearch project={project} article={article} path={path} onSaved={closeAndSave} />}
    </div>
  );
}
