import { NextResponse } from "next/server";
import { postPath, uuid } from "@/lib/urls";

export async function GET(_request: Request, { params }: { params: Promise<{ id: string }> }) {
  const { id } = await params;
  if (!uuid.test(id)) return new NextResponse(null, { status: 404 });
  return new NextResponse(null, { status: 308, headers: { location: postPath("ja", id) } });
}
