try {
  const rickifyModule = await import("./rickify.js")
  await rickifyModule.default()
} catch (e) {
  console.error("worker failed to initialize:", e)
  throw e
}
