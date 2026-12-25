import { notFound, permanentRedirect } from "next/navigation";

import { userIdPattern, userPath } from "@/lib/urls";

export async function GET(_request: Request, { params }: { params: Promise<{ userId: string }> }) {
  const { userId } = await params;
  if (!userIdPattern.test(userId)) notFound();
  permanentRedirect(userPath("ja", userId.toLowerCase()));
}
