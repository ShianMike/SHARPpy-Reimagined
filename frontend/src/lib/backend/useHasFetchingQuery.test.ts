import { QueryClient } from "@tanstack/react-query";
import { expect, it, vi } from "vitest";
import { subscribeQueryActivity } from "./useHasFetchingQuery";

it("defers panel cache notifications, coalesces a burst and drops pending work after unmount", async () => {
  const client = new QueryClient();
  const notify = vi.fn();
  const unsubscribe = subscribeQueryActivity(client.getQueryCache(), notify, (key) => key[0] === "fields");
  try {
    client.setQueryData(["reports"], []);
    await Promise.resolve();
    expect(notify).not.toHaveBeenCalled();

    for (let panel = 0; panel < 4; panel++) client.setQueryData(["fields", panel], panel);
    expect(notify).not.toHaveBeenCalled();
    await Promise.resolve();
    expect(notify).toHaveBeenCalledOnce();

    client.setQueryData(["fields", 0], 5);
    await Promise.resolve();
    expect(notify).toHaveBeenCalledTimes(2);
    client.removeQueries({ queryKey: ["fields"] });
    unsubscribe();
    await Promise.resolve();
    expect(notify).toHaveBeenCalledTimes(2);
  } finally {
    unsubscribe();
    client.clear();
  }
});
