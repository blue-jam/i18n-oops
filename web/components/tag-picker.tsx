"use client";

import { useEffect, useState } from "react";

import { accountMessages } from "@/lib/account-messages";
import { BasicTagsDocument, type BasicTagsQuery } from "@/lib/generated";
import { requestGraphQL } from "@/lib/graphql";
import type { Locale } from "@/lib/messages";
import { reviewMessages } from "@/lib/review-messages";

export type BasicTag = Pick<BasicTagsQuery["tags"][number], "id" | "nameJa" | "nameEn">;
const tagLimit = 10;

export function TagList({ locale, tags }: { locale: Locale; tags: BasicTag[] }) {
  if (!tags.length) return null;
  return <ul className="post-tags" aria-label={accountMessages[locale].tags}>
    {tags.map((tag) => <li key={tag.id}>{locale === "ja" ? tag.nameJa : tag.nameEn}</li>)}
  </ul>;
}

export function TagPicker({ locale, selected, onChange }: {
  locale: Locale; selected: BasicTag[]; onChange: (tags: BasicTag[]) => void;
}) {
  const [tags, setTags] = useState<BasicTag[]>();
  const [failed, setFailed] = useState(false);
  const [revision, setRevision] = useState(0);
  const text = accountMessages[locale];
  const review = reviewMessages[locale];

  useEffect(() => {
    let active = true;
    requestGraphQL<BasicTagsQuery>(BasicTagsDocument)
      .then((data) => { if (active) setTags(data.tags); })
      .catch(() => { if (active) setFailed(true); });
    return () => { active = false; };
  }, [revision]);

  const choices = [...(tags ?? []), ...selected.filter((tag) => !tags?.some((item) => item.id === tag.id))];
  return <div className="tag-picker">
    <strong id="basic-tags-label">{review.tagPicker}</strong>
    <details onKeyDown={(event) => {
      if (event.key !== "Escape" || !event.currentTarget.open) return;
      event.currentTarget.open = false;
      event.currentTarget.querySelector("summary")?.focus();
    }}>
      <summary aria-labelledby="basic-tags-label basic-tags-count">
        <span id="basic-tags-count" aria-live="polite">
          {selected.length ? review.tagCount(selected.length) : review.chooseTags}
        </span>
        <span aria-hidden="true" className="tag-chevron" />
      </summary>
      <div className="tag-options" role="group" aria-labelledby="basic-tags-label">
        {choices.map((tag) => {
          const checked = selected.some((item) => item.id === tag.id);
          return <label key={tag.id}>
            <input type="checkbox" checked={checked} disabled={!checked && selected.length >= tagLimit}
              onChange={() => onChange(checked ? selected.filter((item) => item.id !== tag.id) : [...selected, tag])} />
            <bdi>{locale === "ja" ? tag.nameJa : tag.nameEn}</bdi>
          </label>;
        })}
        {selected.length >= tagLimit && <p role="status">{text.invalid_tags}</p>}
        {failed ? <div className="actions">
          <p role="status">{review.tagsUnavailable}</p>
          <button type="button" className="button" onClick={() => { setFailed(false); setRevision((value) => value + 1); }}>{review.retry}</button>
        </div> : !tags ? <p role="status">{text.checking}</p> : !choices.length && <p>{review.tagsEmpty}</p>}
      </div>
    </details>
    <TagList locale={locale} tags={selected} />
  </div>;
}
