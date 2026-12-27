"use client";

import { useRef, useState, type MouseEvent } from "react";

import type { PostFieldsFragment } from "@/lib/generated";
import { messages, type Locale } from "@/lib/messages";
import { reviewMessages } from "@/lib/review-messages";
import { imagePath } from "@/lib/urls";

export function PostGallery({ locale, images, language }: {
  locale: Locale; images: PostFieldsFragment["images"]; language: string;
}) {
  const text = messages[locale];
  const review = reviewMessages[locale];
  const dialog = useRef<HTMLDialogElement>(null);
  const opener = useRef<HTMLAnchorElement>(null);
  const [active, setActive] = useState<number>();
  const image = active === undefined ? undefined : images[active];

  function open(event: MouseEvent<HTMLAnchorElement>, index: number) {
    if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey || !dialog.current?.showModal) return;
    event.preventDefault();
    opener.current = event.currentTarget;
    setActive(index);
    dialog.current.showModal();
  }

  function move(offset: number) {
    setActive((index) => index === undefined ? index : (index + offset + images.length) % images.length);
  }

  return <>
    <div className="gallery">
      {images.map((item, index) => (
        <a key={item.id} href={imagePath(item.id, "full")} onClick={(event) => open(event, index)}
          aria-label={`${text.openImage} ${index + 1}${item.alt ? ` · ${item.alt}` : ""}`}>
          <img src={imagePath(item.id, "full")} alt={item.alt} lang={language} width={item.width} height={item.height}
            loading={index === 0 ? "eager" : "lazy"} />
          <span className="gallery-label">{text.openImage}</span>
        </a>
      ))}
    </div>
    <dialog ref={dialog} className="image-dialog" aria-label={text.openImage}
      onClose={() => { setActive(undefined); opener.current?.focus(); }}
      onKeyDown={(event) => {
        if (images.length < 2) return;
        if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
          event.preventDefault();
          move(event.key === "ArrowLeft" ? -1 : 1);
        }
      }}>
      <div className="inline-heading">
        <span role="status">{active !== undefined && review.imageCount(active + 1, images.length)}</span>
        <button className="button" type="button" autoFocus onClick={() => dialog.current?.close()}>{review.close}</button>
      </div>
      {image && <img src={imagePath(image.id, "full")} alt={image.alt} lang={language} width={image.width} height={image.height} />}
      {images.length > 1 && <div className="actions">
        <button className="button" type="button" onClick={() => move(-1)}>{review.previousImage}</button>
        <button className="button" type="button" onClick={() => move(1)}>{review.nextImage}</button>
      </div>}
    </dialog>
  </>;
}
