// Fixed in production. Integration tests substitute a local registry and clock in their checkout.
export const registry = "https://registry.npmjs.org";
export const clock = Date.now;
