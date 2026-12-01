# Legal documents: review notes

Internal. Not shipped with the application.

The Terms of Use (`LICENSE.md`), Privacy Policy and Acceptable Use Policy were
drafted by the engineering team from the product's actual behaviour. They are
**not legal advice** and have not been reviewed by counsel. Before wider
distribution, a qualified lawyer should review them, starting with the items
below.

## Decisions taken for version 1.1 (1 December 2026)

| Item | Decision | Basis |
|---|---|---|
| Sharing model | Free for personal and commercial use; unmodified installer may be shared free of charge | Product owner: experimental release, shared with Fedora and Ubuntu users for feedback |
| Publisher | David TUMUSIME, as an individual | Product owner, 1 Dec 2026. Matches the Microsoft Store developer account. Replaces the company publisher named in version 1.0 |
| Governing law | **Clause omitted** | Product owner unsure. Not chosen by engineering |
| Contact | tumusimedavid14@gmail.com | Product owner. The Store account's email |
| Price and network | Free, fully offline | Product owner. No paid tier, no network access |

## For counsel

1. **Publisher identity.** Confirm that publishing as a named individual,
   with a personal email as the only contact, is acceptable for the Terms and
   the Microsoft Store listing.
2. **Governing law and disputes.** Version 1.0 has no governing-law or
   dispute clause. Decide whether to add one, and which jurisdiction. It
   usually follows the publishing entity's place of registration.
3. **Ownership of the software.** Version 1.0 named a company as
   publisher, because the product owner stated the work was done as its
   employee using its resources. From version 1.1 the product owner publishes
   it personally. Obtain a written release or assignment of rights from that
   employer before publishing, and confirm nothing else must be documented.
4. **Warranty disclaimer and liability limit.** Written to the general
   "fullest extent the law allows" pattern. Confirm they hold for the chosen
   jurisdiction and for consumers.
5. **Synthetic media disclosure.** The Acceptable Use Policy asks users to
   follow platform and legal disclosure rules without naming any law. Decide
   whether specific obligations should be cited.
6. **Upstream training data.** `docs/licences/voices.md` records that
   Kokoro's training data includes synthetic audio from commercial providers
   whose terms may restrict training competing models. Apache-2.0 is the model
   author's grant, not an indemnity.
7. **Attribution completeness.** Confirm the Koniwa and SIWIS (CC BY)
   attributions in `THIRD_PARTY_LICENSES.md` meet the CC BY requirements
   (creator, title, licence, changes), and review the WTFPL component flagged
   in `docs/benchmarks/M0-baseline.md`.
8. **Acceptance.** The application records locally which version of the
   documents the user accepted, and when. Confirm that is sufficient.

## Versioning

Each document carries a version and date. The application compares the
accepted version with the bundled one and asks again when it changes. Change
the version whenever the meaning of a document changes.
