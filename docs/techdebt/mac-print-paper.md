# Printing on macOS

The window library prints with zero margins and the web view ignores CSS page size and page margins. Documents and dashboards therefore get side margins from padding, pages after the first start at the top edge, and slides print one to an upright page. Windows is not affected as far as the CSS shows; it has not been tried on a real machine. A proper fix needs print margins and orientation set natively.
