export async function requestGraphQL<Data>(
  query: string,
  variables: Record<string, string | undefined> = {},
  url = "/api/graphql",
  token?: string,
): Promise<Data> {
  const headers = new Headers({ "content-type": "application/json" });
  if (token) headers.set("authorization", `Bearer ${token}`);
  const response = await fetch(url, {
    method: "POST",
    body: JSON.stringify({ query, variables }),
    headers,
    cache: "no-store",
    signal: AbortSignal.timeout(10_000),
  });
  if (!response.ok) throw new Error("GraphQL request failed");
  const result: { data?: Data; errors?: { message: string }[] } = await response.json();
  if (result.errors?.length || !result.data) throw new Error(result.errors?.[0]?.message);
  return result.data;
}
