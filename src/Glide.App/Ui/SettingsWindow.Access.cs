using Glide.App.Automation;
using Glide.App.Win32;
using Glide.Core.Settings;
using Glide.Core.Ui;

namespace Glide.App.Ui;

/// <summary>
/// What a screen reader finds in the Options window, and what it may do there.
/// Every control says itself what it is.
/// </summary>
internal sealed unsafe partial class SettingsWindow
{
    private static readonly PartId PageListId = new(1, 0, 0);

    // Followed by the number of the page.
    private const int PageNameId = 2;

    // These are followed by a number for the page and its tab, so that nothing
    // on it is taken for what was on another one.
    private const int PageId = 3;
    private const int ControlId = 4;

    // Of a control that has several: a row, a tab, a color.
    private const int PieceId = 5;
    private const int FooterButtonId = 6;
    private const int StatusId = 7;
    private static readonly PartId MinimizeId = new(8, 0, 0);
    private static readonly PartId CloseId = new(9, 0, 0);

    // Only said: that a shortcut is awaited, and which row is chosen.
    private static readonly PartId RecordingId = new(10, 0, 0);
    private const int ChosenId = 11;

    /// <summary>More than there are controls on a page.</summary>
    private const int MostControls = 1000;

    private readonly AutomationHost _automation;

    // Counts what the line at the bottom said, so that the same text can be told again.
    private int _statuses;

    // Whether the page has all of its controls. A screen reader may ask before,
    // as Windows passes that on while it makes a text box.
    private bool _isBuilt;

    /// <summary>The dots between the parts of a text are for the eye.</summary>
    private static string Plain(string text) => text.Replace("  ·  ", ", ");

    private static Box BoxOf(NativeMethods.Rect area) => new(area.Left, area.Top, area.Right, area.Bottom);

    /// <summary>The parts of a page while they are being collected.</summary>
    private sealed class Listing
    {
        private readonly int _page;
        private readonly List<Part> _parts;

        // The page or the section that controls go into now, among the parts.
        private int _group;

        public Listing(int page, Box area, List<Part> parts)
        {
            _page = page;
            _parts = parts;
            _group = parts.Count;
            parts.Add(new Part { Id = new PartId(PageId, page, 0), Role = Role.Group, Area = area });
        }

        public List<Saying> Says { get; } = [];

        /// <summary>What the page or the section is called.</summary>
        public string Heading => _parts[_group].Name;

        public PartId IdOf(int number) => new(ControlId, _page, number);

        public PartId PieceOf(int number, int at) => new(PieceId, (_page * MostControls) + number, at);

        public PartId ChosenOf(int number) => new(ChosenId, _page, number);

        public void NamePage(string name) => _parts[_group] = _parts[_group] with { Name = name };

        public void Begin(int number, string name, Box area)
        {
            _group = _parts.Count;
            _parts.Add(new Part { Id = IdOf(number), Parent = new PartId(PageId, _page, 0), Role = Role.Group, Name = name, Area = area });
        }

        /// <summary>Adds what explains the page or the section.</summary>
        public void Help(string text)
        {
            Part group = _parts[_group];
            _parts[_group] = group with { Help = group.Help.Length == 0 ? text : $"{group.Help} {text}" };
        }

        /// <summary>Adds a part to the page, or to the section, which grows with it.</summary>
        public void Add(Part part)
        {
            Part group = _parts[_group];

            if (group.Id.Kind != PageId)
            {
                (Box a, Box b) = (group.Area, part.Area);
                Box area = new(Math.Min(a.Left, b.Left), Math.Min(a.Top, b.Top), Math.Max(a.Right, b.Right), Math.Max(a.Bottom, b.Bottom));
                _parts[_group] = group with { Area = area };
            }

            _parts.Add(part with { Parent = group.Id });
        }

        /// <summary>Adds a part to a control that has several.</summary>
        public void AddIn(PartId list, Part part) => _parts.Add(part with { Parent = list });

        public void Say(PartId id, string text, SayKind kind) => Says.Add(new Saying(id, text, kind));
    }

    IntPtr IDescribed.Handle => _hwnd;

    Tree IDescribed.Describe()
    {
        NativeMethods.GetClientRect(_hwnd, out NativeMethods.Rect client);
        (int width, int height) = (client.Width, client.Height);
        (int title, int sidebar, int footer) = (Scale(TitleHeight), Scale(SidebarWidth), Scale(FooterHeight));

        List<Part> parts =
        [
            new Part { Role = Role.Window, Name = "Glide Options", Area = Box.At(0, 0, width, height) },
            new Part { Id = PageListId, Role = Role.Tab, Name = "Pages", Area = new Box(0, title, sidebar, height) },
        ];

        for (int at = 0; at < Pages.Length; at++)
        {
            parts.Add(new Part
            {
                Id = new PartId(PageNameId, at, 0),
                Parent = PageListId,
                Role = Role.TabItem,
                Name = Pages[at].Label,
                Area = BoxOf(PageArea(at)),
                State = new PartState.Chosen(at == PageNumber),
                Place = (at + 1, Pages.Length),
                TakesFocus = true,
            });
        }

        var listing = new Listing(PageAndTab, new Box(sidebar, title, width, height - footer), parts);

        if (_isBuilt)
        {
            int onPage = _controls.Count - FooterButtons;

            for (int number = 0; number < onPage; number++)
            {
                _controls[number].AddTo(listing, number);
            }

            for (int at = 0; at < FooterButtons; at++)
            {
                parts.Add(((Button)_controls[onPage + at]).Described(new PartId(FooterButtonId, at, 0)));
            }
        }

        if (_status is not null)
        {
            var id = new PartId(StatusId, _statuses, 0);
            Box area = new(sidebar + Scale(ContentPad), height - footer, width - Scale(350), height);
            parts.Add(new Part { Id = id, Role = Role.Text, Name = _status, Area = area });
            listing.Say(id, _status, SayKind.News);
        }

        foreach ((PartId id, string name, int place) in new[] { (MinimizeId, "Minimize", 2), (CloseId, "Close", 1) })
        {
            Box area = Box.At(width - (place * Scale(46)), 0, Scale(46), title);
            parts.Add(new Part { Id = id, Role = Role.Button, Name = name, Area = area, TakesPress = true });
        }

        IntPtr focus = GetFocus();
        bool hasKeyboard = focus == _hwnd || IsChild(_hwnd, focus);
        return new Tree { Parts = parts, Focus = hasKeyboard && _isBuilt ? FocusedPart() : null, Says = listing.Says };
    }

    /// <summary>A number for the page, and on the Window page for the tab too.</summary>
    private int PageAndTab => (PageNumber * Tabs.Length) + (_page == Page.Window ? (int)_windowTab : 0);

    /// <summary>
    /// What has the keyboard. In a control with several parts, that is the one
    /// that is chosen.
    /// </summary>
    private PartId FocusedPart()
    {
        if (Focused is not Control control)
        {
            return new PartId(PageNameId, PageNumber, 0);
        }

        if (_focus >= OnFooter)
        {
            return new PartId(FooterButtonId, _focus - OnFooter, 0);
        }

        return control.ChosenPiece is int at
            ? new PartId(PieceId, (PageAndTab * MostControls) + _focus, at)
            : new PartId(ControlId, PageAndTab, _focus);
    }

    /// <summary>The control with this number that is still there, and which of its parts, -1 for itself.</summary>
    private (Control Control, int Piece)? ControlOf(PartId id)
    {
        if (!_isBuilt)
        {
            return null;
        }

        int onPage = _controls.Count - FooterButtons;
        (int number, int piece, int count) = id.Kind switch
        {
            FooterButtonId => (onPage + id.Number, -1, _controls.Count),
            ControlId when id.Number == PageAndTab => (id.Piece, -1, onPage),
            PieceId when id.Number / MostControls == PageAndTab => (id.Number % MostControls, id.Piece, onPage),
            _ => (-1, -1, 0),
        };
        return number >= 0 && number < count ? (_controls[number], piece) : null;
    }

    bool IDescribed.Do(PartId id, Act act)
    {
        if (id == MinimizeId && act == Act.Press)
        {
            OnClick(Target.Of(TitleButton.Minimize));
        }
        else if (id == CloseId && act == Act.Press)
        {
            Close();
        }
        else if (id.Kind == PageNameId && act is Act.Choose or Act.Focus)
        {
            FocusClicked(null);
            GoTo(id.Number);

            if (act == Act.Focus)
            {
                TakeKeyboard();
            }
        }
        else if (ControlOf(id) is not (Control control, int piece) || !control.Allows(act, piece))
        {
            return false;
        }
        else if (act == Act.Reveal)
        {
            control.Reveal(piece);
        }
        else
        {
            _recording = null;
            ForgetRefusal();
            FocusClicked(control);
            control.Reveal(piece);

            // One of several is chosen by going to it.
            if (act != Act.Focus || piece >= 0 || control.Does == Act.Choose)
            {
                control.Click(piece);
            }

            if (act == Act.Focus)
            {
                TakeKeyboard();
            }
        }

        // The press may have closed the window. Without one this would paint
        // every window there is.
        if (_hwnd != IntPtr.Zero)
        {
            NativeMethods.InvalidateRect(_hwnd, IntPtr.Zero, false);
        }

        return true;
    }

    /// <summary>Brings the window to the front, and the keyboard to what has it here.</summary>
    private void TakeKeyboard()
    {
        _showsFocus = true;
        NativeMethods.SetForegroundWindow(_hwnd);
        PassFocus();
    }

    private abstract partial class Control
    {
        protected Box Here => BoxOf(Bounds);

        /// <summary>Adds what it is, and what is in it.</summary>
        public abstract void AddTo(Listing to, int number);

        /// <summary>What a click on it is to those who do not click.</summary>
        public virtual Act? Does => null;

        /// <summary>The number of the part that has the keyboard when it does, if it has several.</summary>
        public virtual int? ChosenPiece => null;

        public virtual bool Allows(Act act, int piece) => act == Act.Focus ? IsStop : act == Does;

        /// <summary>Brings a row into view.</summary>
        public virtual void Reveal(int piece)
        {
        }
    }

    private sealed partial class Label
    {
        public override void AddTo(Listing to, int number)
        {
            if (style == LabelStyle.Title)
            {
                to.NamePage(text);
                return;
            }

            if (style == LabelStyle.Section)
            {
                to.Begin(number, text, Here);
                return;
            }

            if (style == LabelStyle.Note)
            {
                to.Help(Plain(text));
            }

            to.Add(new Part { Id = to.IdOf(number), Role = Role.Text, Name = Plain(text), Area = Here });
        }
    }

    private sealed partial class Check
    {
        public override Act? Does => radio ? Act.Choose : Act.Switch;

        public override void AddTo(Listing to, int number)
        {
            var part = new Part { Id = to.IdOf(number), Name = text, Area = Here, TakesFocus = true };

            if (!radio)
            {
                to.Add(part with { Role = Role.CheckBox, State = new PartState.On(get()) });
                return;
            }

            (int first, int count) = Owner.GroupOf(number);
            to.Add(part with { Role = Role.RadioButton, State = new PartState.Chosen(get()), Place = (number - first + 1, count) });
        }
    }

    private sealed partial class Button
    {
        public override Act? Does => IsEnabled ? Act.Press : null;

        public Part Described(PartId id) =>
            new() { Id = id, Role = Role.Button, Name = text, Area = Here, IsEnabled = IsEnabled, TakesFocus = true, TakesPress = true };

        public override void AddTo(Listing to, int number) => to.Add(Described(to.IdOf(number)));
    }

    private sealed partial class Swatches
    {
        public override Act? Does => Act.Choose;

        public override int? ChosenPiece => Chosen;

        public override bool Allows(Act act, int piece) => base.Allows(act, piece) && (act != Act.Choose || piece >= 0);

        public override void AddTo(Listing to, int number)
        {
            int top = Bounds.Top + ((Bounds.Bottom - Bounds.Top - Size) / 2);
            int count = AccentPresets.All.Count;

            for (int at = 0; at < count; at++)
            {
                to.Add(new Part
                {
                    Id = to.PieceOf(number, at),
                    Role = Role.RadioButton,
                    Name = AccentPresets.All[at].Label,
                    Area = Box.At(Left + (at * Pitch), top, Size, Size),
                    State = new PartState.Chosen(at == Chosen),
                    Place = (at + 1, count),
                    TakesFocus = true,
                });
            }
        }
    }

    private sealed partial class Choice
    {
        public override Act? Does => Act.Press;

        public override void AddTo(Listing to, int number) => to.Add(new Part
        {
            Id = to.IdOf(number),
            Role = Role.ComboBox,
            Name = label,
            Area = Here,
            State = new PartState.Value(options[Math.Clamp(get(), 0, options.Length - 1)]),
            TakesFocus = true,
            TakesPress = true,
        });
    }

    private sealed partial class HotkeyField
    {
        public override Act? Does => Act.Press;

        public override void AddTo(Listing to, int number)
        {
            string shortcut = get();
            string name = shortcut.Length == 0 ? label : $"{label}, {shortcut}";
            PartId id = to.IdOf(number);
            to.Add(new Part { Id = id, Role = Role.Button, Name = name, Area = Here, TakesFocus = true, TakesPress = true });
            to.Say(id, shortcut, SayKind.State);

            if (Owner._recording == this)
            {
                to.Say(RecordingId, "Press the new shortcut. Esc cancels.", SayKind.News);
            }
        }
    }

    private sealed partial class ListTable
    {
        public override Act? Does => Act.Choose;

        public override int? ChosenPiece => count > 0 ? place.Chosen : null;

        public override bool Allows(Act act, int piece) => act switch
        {
            Act.Choose or Act.Reveal => piece >= 0 && piece < count,
            _ => base.Allows(act, piece),
        };

        public override void Reveal(int piece)
        {
            if (piece >= 0)
            {
                place.First = ListScroll.Reveal(place.First, piece, rows);
            }
        }

        public override void AddTo(Listing to, int number)
        {
            PartId list = to.IdOf(number);
            int top = Bounds.Top + RowHeight + Owner.Scale(2);

            Box RowArea(int row) => Here with
            {
                Top = top + ((row - place.First) * RowHeight),
                Bottom = top + ((row - place.First + 1) * RowHeight),
            };

            // It has no name on screen. The section over it says what is in it.
            to.Add(new Part { Id = list, Role = Role.List, Name = to.Heading, Area = Here, TakesFocus = true });

            if (count == 0)
            {
                to.AddIn(list, new Part { Id = to.PieceOf(number, 0), Role = Role.Text, Name = IfEmpty, Area = RowArea(place.First) });
            }

            for (int row = 0; row < count; row++)
            {
                IEnumerable<string> cells = Enumerable.Range(0, columns.Length).Select(column => cell(row, column)).Where(text => text.Length > 0);
                string name = string.Join(", ", cells);

                if (name.Length == 0)
                {
                    name = "Empty";
                }

                if (row == place.Chosen)
                {
                    // The focus says it in the list, and the letters in the
                    // boxes. It is news after a button.
                    SayKind kind = Owner.Focused is Button ? SayKind.State : SayKind.Quiet;
                    to.Say(to.ChosenOf(number), $"{name}, {row + 1} of {count}", kind);
                }

                to.AddIn(list, new Part
                {
                    Id = to.PieceOf(number, row),
                    Role = Role.ListItem,
                    Name = name,
                    Area = RowArea(row),
                    State = new PartState.Chosen(row == place.Chosen),
                    Place = (row + 1, count),
                    IsInView = row >= place.First && row < place.First + rows,
                    TakesFocus = true,
                });
            }
        }
    }

    private sealed partial class Group
    {
        /// <summary>It is only drawn.</summary>
        public override void AddTo(Listing to, int number)
        {
        }
    }

    private sealed partial class TextFrame
    {
        public override void AddTo(Listing to, int number)
        {
            // As far as the box goes, which is a little lower than its row.
            Box area = Here with { Bottom = Bounds.Bottom - Owner.Scale(2) };
            to.Add(new Part { Id = to.IdOf(number), Role = Role.TextBox, Name = label, Area = area, TakesFocus = true, Window = Edit });
        }
    }

    private sealed partial class Segments
    {
        public override Act? Does => Act.Choose;

        public override int? ChosenPiece => get();

        public override bool Allows(Act act, int piece) => base.Allows(act, piece) && (act != Act.Choose || piece >= 0);

        public override void AddTo(Listing to, int number)
        {
            PartId strip = to.IdOf(number);
            to.Add(new Part { Id = strip, Role = Role.Tab, Name = to.Heading, Area = Here });

            for (int at = 0; at < labels.Length; at++)
            {
                to.AddIn(strip, new Part
                {
                    Id = to.PieceOf(number, at),
                    Role = Role.TabItem,
                    Name = labels[at],
                    Area = BoxOf(Area(at)),
                    State = new PartState.Chosen(at == get()),
                    Place = (at + 1, labels.Length),
                    TakesFocus = true,
                });
            }
        }
    }

    private sealed partial class AlignButton
    {
        public override Act? Does => Act.Switch;

        public override void AddTo(Listing to, int number) => to.Add(new Part
        {
            Id = to.IdOf(number),
            Role = Role.Button,
            Name = $"Align {glyph.ToString().ToLowerInvariant()}",
            Area = Here,
            State = new PartState.On(active()),
            TakesFocus = true,
        });
    }

    private sealed partial class Toggle
    {
        public override Act? Does => Act.Switch;

        public override void AddTo(Listing to, int number) => to.Add(new Part
        {
            Id = to.IdOf(number),
            Role = Role.Button,
            Name = text,
            Area = Here,
            State = new PartState.On(on()),
            TakesFocus = true,
        });
    }

    private sealed partial class Readout
    {
        public override void AddTo(Listing to, int number) =>
            to.Add(new Part { Id = to.IdOf(number), Role = Role.Text, Name = Plain(text()), Area = Here });
    }

    private sealed partial class LayoutPreview
    {
        /// <summary>Where the window is and how big, for those who do not see it.</summary>
        private string InWords()
        {
            static int Percent(double share) => (int)Math.Round(share * 100);

            (double x, double y) = Shares();
            string down = double.IsNaN(y) ? "under the dialog" : $"{Percent(y)}% down";
            return $"{Percent(x)}% across, {down}, {Plain(Describe()).ToLowerInvariant()}";
        }

        public override void AddTo(Listing to, int number)
        {
            string words = InWords();
            string name = $"{Tabs[(int)Kind]}, {words}";
            to.Add(new Part { Id = to.IdOf(number), Role = Role.Image, Name = name, Area = Here, TakesFocus = true });
            to.Say(to.IdOf(number), words, SayKind.State);
        }
    }
}
