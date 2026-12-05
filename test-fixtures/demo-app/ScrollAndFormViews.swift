import SwiftUI

/// C5's iOS subject, constructed rather than hoped for: a row cut by the
/// screen's bottom edge with its middle below it — the state where the
/// old stop rule returned and the tap that followed missed.
///
/// The leg used to read the main list, whose rows are system-sized cells
/// in a `List`. A crossing row existed there only by the geometry of the
/// day, and the leg had to settle for "crosses at all" (open-items P2).
/// This is the Android fixture's `ScrollActivity` in SwiftUI: fixed-pitch
/// rows under a spacer sized, once, so a quarter of a row shows at the
/// bottom edge on any screen height. Same ids, same labels, same shape of
/// claim on both platforms.
///
/// The result sits above the scroller and stays on screen, so what a
/// row's tap did is read without scrolling back — asserting on the row
/// itself would be asserting on the thing under test.
private let scrollRowHeight: CGFloat = 100

struct ScrollStageView: View {
  @State private var tapped = "nothing tapped"
  @State private var spacer: CGFloat = 0

  var body: some View {
    VStack(spacing: 0) {
      Text(tapped)
        .padding(8)
        .accessibilityIdentifier("scroll_result")
      ScrollView {
        VStack(spacing: 0) {
          Color.clear.frame(height: spacer)
          ForEach(0..<40, id: \.self) { i in
            Button { tapped = "tapped \(i)" } label: {
              Text("scroll row \(i)")
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
            // A fixed pitch, so the arithmetic below is about one number
            // and not about whatever height a cell defaults to.
            .frame(height: scrollRowHeight)
            .accessibilityIdentifier("scroll_row_\(i)")
          }
        }
      }
      // Measured on the scroller's own frame, not its content: the frame
      // does not move when the content scrolls, so following it can
      // never feed back into itself. Followed rather than read once —
      // a single reading at appear lands mid-transition and measured a
      // top 47pt off the one the screen settles on.
      .background(
        GeometryReader { g in
          Color.clear.onChange(of: g.frame(in: .global).minY, initial: true) { _, top in
            settle(viewportTop: top)
          }
        })
      // To the screen's edge: the row being asked about is the one the
      // SCREEN cuts, and a scroller stopping at the home indicator's
      // line would cut a different one.
      .ignoresSafeArea(edges: .bottom)
    }
    // Inline, not large: a large title collapses as the content scrolls
    // and moves every row with it, after the spacer was measured.
    .navigationBarTitleDisplayMode(.inline)
    .navigationTitle("scroll")
  }

  /// The spacer that leaves a quarter of a row showing at the screen's
  /// bottom edge, given where the scroller starts. Only written when it
  /// changes: the spacer moves the content, not the scroller, so the
  /// value settles after one pass.
  private func settle(viewportTop: CGFloat) {
    let screen = UIScreen.main.bounds.height
    let quarter = scrollRowHeight / 4
    let r = (screen - viewportTop - quarter).truncatingRemainder(dividingBy: scrollRowHeight)
    let want = r < 0 ? r + scrollRowHeight : r
    if abs(want - spacer) > 0.5 { spacer = want }
  }
}

// A sign-in form in the shape of a consumer's: a ScrollView that lets a
// drag take the keyboard down, and an email field whose return key is
// Next, so return moves focus instead of ending editing. On it, a tap
// outside the keyboard does nothing and only a drag from the form into
// the keyboard closes it.
struct SignInFormView: View {
  private enum Field { case email, password }
  @State private var email = ""
  @State private var password = ""
  // Pulled to refresh: a drag that dismisses the keyboard must not also
  // refresh the screen it was made on.
  @State private var refreshes = 0
  @FocusState private var focus: Field?

  var body: some View {
    ScrollView {
      VStack(alignment: .leading, spacing: 16) {
        Text("sign in").font(.title2)
        Text("refreshes \(refreshes)")
          .accessibilityIdentifier("signin-refreshes")
        TextField("email", text: $email)
          .textFieldStyle(.roundedBorder)
          .textInputAutocapitalization(.never)
          .submitLabel(.next)
          .focused($focus, equals: .email)
          .onSubmit { focus = .password }
          .accessibilityIdentifier("signin-email")
        TextField("password", text: $password)
          .textFieldStyle(.roundedBorder)
          .submitLabel(.go)
          .focused($focus, equals: .password)
          .accessibilityIdentifier("signin-password")
        Color.clear.frame(height: 600)
      }
      .padding()
    }
    .scrollDismissesKeyboard(.interactively)
    .refreshable { refreshes += 1 }
    .accessibilityIdentifier("signin-scroll")
    .navigationTitle("sign in")
    .navigationBarTitleDisplayMode(.inline)
  }
}

/// Cards 43% of the screen tall, in the shape of a consumer's camera list.
///
/// One swipe carries a list with momentum further than a card's
/// wholly-visible stretch is long, so a scroll that judges a card while
/// the list is still gliding sends the next swipe on top of the glide and
/// carries the card past every position where it was wholly in view.
struct TallCardsView: View {
  @State private var tapped = "nothing tapped"

  var body: some View {
    GeometryReader { g in
      VStack(spacing: 0) {
        Text(tapped)
          .padding(8)
          .accessibilityIdentifier("tall_result")
        ScrollView {
          VStack(spacing: 12) {
            ForEach(0..<12, id: \.self) { i in
              Button { tapped = "tapped card \(i)" } label: {
                Text("card \(i)")
                  .frame(maxWidth: .infinity, maxHeight: .infinity)
                  .background(Color.blue.opacity(0.15))
              }
              .frame(height: g.size.height * 0.43)
              .accessibilityIdentifier("tall_card_\(i)")
            }
          }
        }
      }
    }
  }
}

/// A form with a page sheet over it, rows of each where the other's are.
///
/// A consumer tapped a form row by its id while a sheet was up; the tap
/// landed on the sheet row drawn at the same place, and smix answered ok.
/// Each layer counts its own taps, so where a touch went is read from the
/// app rather than from smix's answer.
struct SheetOverFormView: View {
  @State private var formTaps = 0
  @State private var sheetTaps = 0
  @State private var sheetShown = false

  var body: some View {
    VStack(spacing: 0) {
      Text("form \(formTaps) sheet \(sheetTaps)")
        .accessibilityIdentifier("sheet_counts")
      Button("Open the sheet") { sheetShown = true }
        .accessibilityIdentifier("sheet_open")
      List(0..<12, id: \.self) { i in
        Button("form row \(i)") { formTaps += 1 }
          .accessibilityIdentifier("form_row_\(i)")
      }
    }
    .sheet(isPresented: $sheetShown) {
      VStack(spacing: 0) {
        Text("form \(formTaps) sheet \(sheetTaps)")
          .accessibilityIdentifier("sheet_counts_inside")
        List(0..<12, id: \.self) { i in
          Button("sheet row \(i)") { sheetTaps += 1 }
            .accessibilityIdentifier("sheet_row_\(i)")
        }
      }
    }
  }
}
