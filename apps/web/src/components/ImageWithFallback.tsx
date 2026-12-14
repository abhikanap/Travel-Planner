import { useState } from 'react';

/** TP-09: if an image fails, show its title and the visible alternative description instead. */
export function ImageWithFallback({ src, alt, title, credit }: { src: string; alt: string; title: string; credit?: string }) {
  const [failed, setFailed] = useState(false);
  if (failed) {
    return (
      <div className="img-fallback" role="img" aria-label={`${title}: ${alt}`}>
        <strong>{title}</strong>
        <span>{alt}</span>
      </div>
    );
  }
  return (
    <figure className="thumb">
      <img src={src} alt={alt} loading="lazy" onError={() => setFailed(true)} />
      {credit && <figcaption>{credit}</figcaption>}
    </figure>
  );
}
