# Bounded HTTPS navigation URLs

`acro-browser::NavigationUrl` is a platform-neutral value for HTTPS navigation and resource references. It uses `url` 2.5.4, a Rust URL library based on the [WHATWG URL Standard](https://url.spec.whatwg.org/), to canonicalize absolute input and resolve relative references. For a parsed DOM, `document_base_url` selects the first `<base href>` in tree order and resolves it against the page URL. A missing or unsupported base keeps the page URL. The compatible `idna` and `idna_adapter` versions in `Cargo.lock` preserve the workspace's Rust 1.85 minimum version.

Raw input and canonical serialized output are each limited to 8,192 UTF-8 bytes. The parser accepts HTTPS URLs with a host, rejects other schemes, embedded credentials and control characters, and retains the standard parser's percent-encoding and IDNA normalization. Relative resolution applies the same scheme, credential and length checks to the result.

The integration tests cover canonicalization, IDNA, relative path and fragment resolution, base selection by DOM tree order, unsupported bases, unsupported schemes, username/password and empty user-info separators, control characters, and both raw-input and normalized-output size limits.

This is a URL structure boundary, not permission to make a request. HTTPS URLs can still resolve to another origin, a loopback/private address or a custom port. Origin and IP policy, DNS rebinding defense, redirect checks, mixed-content rules, TLS requests and resource budgets remain the responsibility of a future loader. `NavigationController<Location>` remains generic and does not impose this URL bound on arbitrary location types. The fixture demo still has no address bar or network loader.
