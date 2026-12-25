import { notFound, permanentRedirect } from "next/navigation";

import { isLocale } from "@/lib/messages";

export default async function OldOperatorPage({ params }: { params: Promise<{ locale: string }> }) {
  const { locale } = await params;
  if (!isLocale(locale)) notFound();
  permanentRedirect(`/${locale}/account`);
}
