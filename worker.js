const params = new URLSearchParams(self.location.search)
const scriptName = params.get("script") || "./rickify.js"

try {
  const rickifyModule = await import(scriptName)
  const wasmName = scriptName.replace(".js", "_bg.wasm")

  await rickifyModule.default(wasmName)
} catch (e) {
  console.error("worker failed to initialize:", e)
  throw e
}
