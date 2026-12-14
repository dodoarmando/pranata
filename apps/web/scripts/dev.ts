// `bun run dev`: the public site's dev server (port 3000) and the admin
// app's (port 3001, behind the first one's proxy; ADR 0010). When either
// exits, the other is stopped and this exits with its code, so a crashed
// server never leaves half a dev setup running.
const servers = [
	["rsbuild", "dev"],
	["rsbuild", "dev", "-c", "rsbuild.admin.config.ts"],
].map((cmd) => Bun.spawn(cmd, { stdio: ["inherit", "inherit", "inherit"] }));

const stop = () => {
	for (const server of servers) server.kill();
};
process.on("SIGINT", stop);
process.on("SIGTERM", stop);

const code = await Promise.race(servers.map((server) => server.exited));
stop();
process.exit(code);
