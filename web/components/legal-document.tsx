import Link from "next/link";

import { Header } from "@/components/header";
import { legalDocuments, type LegalDocumentName } from "@/lib/legal";
import type { Locale } from "@/lib/messages";

export function LegalDocumentPage({ locale, name }: { locale: Locale; name: LegalDocumentName }) {
  const document = legalDocuments[locale][name];
  return (
    <>
      <Header locale={locale} path={`/${name}`} />
      <main className="shell legal" id="content">
        <h1>{document.title}</h1>
        {document.intro.map((paragraph) => <p key={paragraph}>{paragraph}</p>)}
        {document.sections.map((section) => (
          <section key={section.heading}>
            <h2>{section.heading}</h2>
            {section.body?.map((paragraph) => <p key={paragraph}>{paragraph}</p>)}
            {section.items && <ul>{section.items.map((item) => <li key={item}>{item}</li>)}</ul>}
            {section.links && <ul>{section.links.map((link) => <li key={link.href}>
              <a href={link.href}>{link.label}</a>
            </li>)}</ul>}
          </section>
        ))}
        <p><Link href={`/${locale}/contact`}>{document.contact}</Link></p>
      </main>
    </>
  );
}
