// One read-only snapshot for a batch of PRs. Never use this as a merge gate.
import { execFileSync } from "node:child_process";

const numbers = [...new Set(process.argv.slice(2))];
if (!numbers.length || numbers.length > 20 || numbers.some(id => !/^[1-9]\d{0,8}$/.test(id))) {
  console.error("Usage: node scripts/pr-status.mjs <PR number> ... (up to 20)");
  process.exit(1);
}

const query = `
  query($owner: String!, $name: String!) {
    repository(owner: $owner, name: $name) {
      ${numbers.map(id => `pr${id}: pullRequest(number: ${id}) { ...Snapshot }`).join("\n")}
    }
  }
  fragment Snapshot on PullRequest {
    number state headRefOid mergeStateStatus reviewDecision
    reviewThreads(first: 100) {
      nodes { isResolved }
      pageInfo { hasNextPage }
    }
    commits(last: 1) {
      nodes { commit { oid statusCheckRollup {
        state
        contexts(first: 50) {
          nodes {
            ... on CheckRun { name status conclusion }
            ... on StatusContext { context state }
          }
          pageInfo { hasNextPage }
        }
      } } }
    }
  }`;
const response = execFileSync("gh", [
  "api", "graphql", "-f", `query=${query}`, "-F", "owner={owner}", "-F", "name={repo}",
], { encoding: "utf8", stdio: ["ignore", "pipe", "inherit"] });
const { repository } = JSON.parse(response).data;

for (const id of numbers) {
  const pr = repository[`pr${id}`];
  const commit = pr.commits.nodes[0]?.commit;
  if (commit?.oid !== pr.headRefOid) throw new Error(`Refresh PR #${id}. Its head changed during the query.`);
  const rollup = commit.statusCheckRollup;
  console.log(JSON.stringify({
    number: pr.number, state: pr.state, head: pr.headRefOid,
    merge: pr.mergeStateStatus, review: pr.reviewDecision,
    unresolved: pr.reviewThreads.nodes.filter(thread => !thread.isResolved).length,
    moreThreads: pr.reviewThreads.pageInfo.hasNextPage,
    status: rollup?.state ?? null,
    checks: rollup?.contexts.nodes.map(check => ({
      name: check.name ?? check.context,
      status: check.conclusion ?? check.state ?? check.status,
    })) ?? [],
    moreChecks: rollup?.contexts.pageInfo.hasNextPage ?? false,
  }));
}
