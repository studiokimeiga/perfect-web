/** How many times `page` asks for its document from here, in `count`: each load
 * of it, and each time it reads itself again where it stands (ADR-0443), which
 * navigates nowhere and shows what is right all the same. A page that hears
 * its changes, and can apply them, asks once. */
export function documentsAsked(page) {
  const asked = { count: 0 };
  page.on("request", (request) => {
    const isLoad = request.isNavigationRequest() && request.frame() === page.mainFrame();
    if (isLoad || "pw-keys" in request.headers()) asked.count += 1;
  });
  return asked;
}
