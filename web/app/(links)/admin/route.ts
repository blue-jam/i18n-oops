import { permanentRedirect } from "next/navigation";

export function GET() {
  permanentRedirect("/ja/admin");
}
