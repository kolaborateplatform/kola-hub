# Docs Markdown: marks that do not survive

- Raw HTML, horizontal rules, block quotes, code blocks and strikethrough are not in the Docs model. Quotes and code
  become plain paragraphs, the rest is dropped. Opening and saving such a file loses them. Needs a decision on
  whether the Docs screen warns before saving over a file that had them (saves go beside the original, so nothing is lost on disk).
- Bold or italic text that starts or ends with punctuation and sits right against a letter, such as `word**(x)**`,
  is not read back as bold by CommonMark. The writer does not guard against it.
- Pictures inside lists and tables become their description text. Tables inside lists become plain text.
- Several paragraphs in one list item are joined with a space.
