// Screenshot a session in Zellij's web client with headless Chrome.
//
// Usage: node scripts/web-screenshot.cjs URL TOKEN OUT
// Run by scripts/screenshot.sh, which supplies playwright-core via npx
// and uses the installed Google Chrome rather than downloading one.

const { chromium } = require("playwright-core");

const [url, token, out] = process.argv.slice(2);

(async () => {
	const browser = await chromium.launch({ channel: "chrome" });
	try {
		// Drawn at 1x on a double-size page with zellij's web_client font
		// doubled (see screenshot.sh), which matches a 2x screen.
		// xterm's WebGL renderer in headless Chrome only draws a quarter
		// of the terminal with a deviceScaleFactor of 2.
		const page = await browser.newPage({ viewport: { width: 2560, height: 1560 }, deviceScaleFactor: 1 });
		await page.goto(url);
		await page.fill("#token", token);
		await page.click("#submit");
		await page.waitForSelector(".security-modal", { state: "detached" });
		await page.waitForSelector("#terminal canvas, #terminal .xterm-rows");
		// Let zellij send the first frames at the page's size.
		await page.waitForTimeout(4000);
		await page.screenshot({ path: out });
	} finally {
		await browser.close();
	}
})().catch((e) => {
	console.error(e);
	process.exit(1);
});
