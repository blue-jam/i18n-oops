import { apiOrigin } from "@/lib/api";
import { uuid } from "@/lib/urls";

type Route = { params: Promise<{ segments: string[] }> };
const noStore = { "cache-control": "no-store" };

async function proxy(request: Request, upstreamPath: string) {
  const headers = new Headers();
  for (const name of ["content-type", "authorization"]) {
    const value = request.headers.get(name);
    if (value && (name !== "authorization" || request.method === "POST")) headers.set(name, value);
  }

  // Name the header that the reverse proxy in front of this server overwrites with the client address.
  const addressHeader = process.env.CLIENT_IP_HEADER;
  const address = addressHeader ? request.headers.get(addressHeader)?.split(",").at(-1)?.trim() : undefined;
  if (address) headers.set("x-client-ip", address);

  const options: RequestInit & { duplex?: "half" } = {
    method: request.method,
    headers,
    cache: "no-store",
    redirect: "error",
    signal: AbortSignal.any([request.signal, AbortSignal.timeout(90_000)]),
  };
  if (request.body) {
    options.body = request.body;
    options.duplex = "half";
  }

  try {
    const response = await fetch(new URL(upstreamPath, apiOrigin()), options);
    const responseHeaders = new Headers(noStore);
    const type = response.headers.get("content-type");
    if (type) responseHeaders.set("content-type", type);
    responseHeaders.set("x-content-type-options", "nosniff");
    return new Response(response.body, { status: response.status, headers: responseHeaders });
  } catch {
    return new Response("API unavailable", { status: 502, headers: noStore });
  }
}

export async function GET(request: Request, route: Route) {
  const [resource, id, variant, ...rest] = (await route.params).segments;
  if (resource !== "images" || !id || !uuid.test(id) || rest.length ||
      (variant !== "full.jpg" && variant !== "thumb.jpg")) {
    return new Response(null, { status: 404 });
  }
  return proxy(request, `/images/${id}/${variant}`);
}

export async function POST(request: Request, route: Route) {
  const [resource, ...rest] = (await route.params).segments;
  if (rest.length || (resource !== "graphql" && resource !== "posts")) {
    return new Response(null, { status: 404 });
  }
  return proxy(request, `/${resource}`);
}
