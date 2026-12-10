export async function waitFor<T>(read: () => T, message: string) {
  for (let attempt = 0; attempt < 80; attempt++) {
    const value = read();
    if (value) return value;
    await new Promise((resolve) => setTimeout(resolve, 20));
  }
  throw Error(message + " at " + location.pathname);
}
