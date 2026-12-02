import {execFileSync} from "node:child_process";
export default async ({directory}) => {
  let linked = false;
  return {event: async ({event}) => {
    if (linked || event.type !== "session.created") return;
    const info = event.properties?.info;
    if (!info?.id || info.parentID || info.directory !== directory) return;
    const argv = ASHLEY_CALLBACK_ARGV;
    try {
      execFileSync(argv[0], argv.slice(1), {
        input: JSON.stringify({session_id: info.id, cwd: info.directory}),
        stdio: ["pipe", "ignore", "pipe"], timeout: 5000
      });
      linked = true;
    } catch (error) { console.error("Ashley conversation tracking failed:", error.message); }
  }};
};
