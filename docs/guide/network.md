# Network

Network shows host interface cards, host throughput, top talkers, and a socket table.

![Network](screenshots/network.png)

Interface cards list name and current rates. The chart is host throughput and stays scaled to the series. The legend names that single series. Top talkers list processes with network activity this sample. Selecting a talker jumps to Processes with the inspector open. Right-click a talker to open the process menu. The link summary reports host down, host up, selected totals, and hostname. Right-click an interface card for **Copy all addresses** (name, IPs, and rates). Interface copy has no MAC address. Right-click the chart for **Update speed** and **Copy current rates**. Right-click the link summary for **Copy link summary**.

## Sockets

The socket table comes from the host socket enumerator. Columns are Process, PID, Protocol, Local, Remote, and State. Click a header to sort. Right-click a header for **Sort by**. The filter matches process, IP, or port.

Drag the hairline at the right edge of Process, PID, Protocol, Local, or Remote to resize that column. Double-click the handle to restore the default width. State stays flexible.

The table caps at 200 rows after filter and sort. The footer shows `Showing N of M` when the cap hides rows. Row keys include protocol and a `#N` suffix because two UDP sockets can share a PID and local address.

Right-click a socket row (Ctrl-click on macOS) to open a context menu. Menu or Shift+F10 opens the same menu for the selected socket. The row is selected. **View process** opens that process on Processes. **Copy local address** and **Copy remote address** copy the endpoint text. Remote copy stays disabled when the remote cell is empty or the UDP placeholder. **Copy details** copies the full socket line. **Close connection** asks for confirmation, then ends one established IPv4 TCP socket with `SetTcpEntry`. UDP, IPv6, and listening rows keep that item disabled. Access denied toasts **Needs elevation** and leaves the row in the list. Escape closes the menu and leaves the filter in place.

A later empty collect keeps the last non-empty list and shows a **Stale** badge.

## Per-process network

Per-process rates prefer Windows TCP statistics bytes when those counters are readable. Otherwise Rektor estimates a connection-weighted share of host traffic. The inspector and Processes Network column show **Measured**, **Estimated**, or **Unavailable**.
