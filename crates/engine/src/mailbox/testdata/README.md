# A certificate for the tests of the TLS of mail connections (SPEC-0287)

`ca.der` is an authority made for these tests and nothing else, `localhost.der` the certificate it
signed for `localhost`, and `localhost-key.der` the key of that certificate. Nothing outside the
tests trusts the authority, and its own key was not kept.
