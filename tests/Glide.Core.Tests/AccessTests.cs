using Glide.Core.Settings;
using Glide.Core.Ui;
using Xunit;

namespace Glide.Core.Tests;

public sealed class AccessTests
{
    private static readonly PartId Field = new(1, 0, 0);
    private static readonly PartId Box = new(2, 0, 0);
    private static readonly PartId News = new(3, 0, 0);

    private static Part Part(PartId id, PartState? state = null) =>
        new() { Id = id, Role = Role.Button, Name = id.ToString(), State = state ?? PartState.None };

    private static Tree Window(PartId? focus, params Part[] parts) =>
        new() { Parts = [Part(PartId.Window), .. parts], Focus = focus };

    private static Tree Says(string? text, SayKind kind) =>
        new() { Parts = [Part(PartId.Window)], Focus = Field, Says = [new(News, text, kind)] };

    /// <summary>What is told of one description after another.</summary>
    private static List<Change>[] Tell(params Tree[] trees)
    {
        var told = new Tree();
        return [.. trees.Select(tree => Access.Changes(ref told, tree))];
    }

    private static string?[] Said(params Tree[] trees) =>
        [.. Tell(trees).Select(changes => changes.OfType<Change.Say>().SingleOrDefault()?.Told.Text)];

    [Fact]
    public void Changes_AFocusIsToldOnce()
    {
        List<Change>[] told = Tell(Window(Field, Part(Field), Part(Box)), Window(Field, Part(Field), Part(Box)), Window(Box, Part(Field), Part(Box)));
        Assert.Equal([new Change.Focus(Field)], told[0]);
        Assert.Empty(told[1]);
        Assert.Equal([new Change.Focus(Box)], told[2]);
    }

    [Fact]
    public void Changes_WithoutTheKeyboardAllIsForgotten()
    {
        Tree here = Window(Field, Part(Field, new PartState.On(true)));
        Tree away = Window(null, Part(Field, new PartState.On(false)));
        List<Change>[] told = Tell(here, away, here);
        Assert.Empty(told[1]);
        Assert.Equal([new Change.Focus(Field)], told[2]);
    }

    [Fact]
    public void Changes_StatesAreToldByNumber()
    {
        Tree Now(bool isOn, string value) =>
            Window(Field, Part(Field, new PartState.On(isOn)), Part(Box, new PartState.Value(value)));
        List<Change>[] told = Tell(Now(false, "a"), Now(true, "a"), Now(true, "b"));
        Assert.Equal([new Change.On(Field, true)], told[1]);
        Assert.Equal([new Change.Value(Box, "b")], told[2]);
    }

    [Fact]
    public void Changes_OtherPartsAreToldOnceAndTheirStatesNot()
    {
        List<Change>[] told = Tell(
            Window(Field, Part(Field)),
            Window(Field, Part(Field), Part(Box, new PartState.On(true))),
            Window(Field, Part(Field), Part(Box, new PartState.On(true))));
        Assert.Equal([new Change.Structure()], told[1]);
        Assert.Empty(told[2]);
    }

    [Fact]
    public void Changes_TheTextAndItsCaret()
    {
        Tree Now(string text, int caret, int anchor) =>
            Window(Field, Part(Field)) with { Line = new Line(text, caret, anchor) };
        List<Change>[] told = Tell(Now("", 0, 0), Now("a", 1, 1), Now("a", 0, 0), Now("a", 0, 1));
        Assert.Equal([new Change.Focus(Field)], told[0]);
        Assert.Equal([new Change.Typed(), new Change.Caret()], told[1]);
        Assert.Equal([new Change.Caret()], told[2]);
        Assert.Equal([new Change.Caret()], told[3]);
    }

    [Fact]
    public void Changes_NewsIsToldWhenItComesAndAStateWhenItChanges()
    {
        Assert.Equal(["a", null, "b", null], Said(Says("a", SayKind.News), Says("a", SayKind.News), Says("b", SayKind.News), Says("", SayKind.News)));
        Assert.Equal([null, null, "b"], Said(Says("a", SayKind.State), Says("a", SayKind.State), Says("b", SayKind.State)));
    }

    [Fact]
    public void Changes_ATextThatIsNotKnownYetKeepsTheOneBefore()
    {
        Assert.Equal([null, "a", null, null, null, "b"], Said(
            Says(null, SayKind.News),
            Says("a", SayKind.News),
            Says(null, SayKind.News),
            Says("a", SayKind.News),
            Says(null, SayKind.News),
            Says("b", SayKind.News)));
    }

    [Fact]
    public void Changes_WhatIsQuietIsKnownButNotTold()
    {
        Assert.Equal([null, null, null, "c"], Said(
            Says("a", SayKind.State),
            Says("b", SayKind.Quiet),
            Says("b", SayKind.State),
            Says("c", SayKind.State)));
    }

    [Fact]
    public void Changes_WhatIsGoneIsToldAgainWhenItIsBack()
    {
        Tree nothing = Says("", SayKind.Done) with { Says = [] };
        Assert.Equal(["a", null, "a"], Said(Says("a", SayKind.Done), nothing, Says("a", SayKind.Done)));
    }

    [Fact]
    public void Tree_KnowsWhoBelongsWhere()
    {
        Part inside = Part(Box) with { Parent = Field, Area = new Box(10, 10, 20, 20) };
        Tree tree = Window(null, Part(Field) with { Area = new Box(0, 0, 30, 30) }, inside, Part(News) with { IsInView = false, Area = new Box(0, 0, 30, 30) });
        Assert.Equal([Field, News], tree.Children(PartId.Window).Select(part => part.Id));
        Assert.Equal([Box], tree.Children(Field).Select(part => part.Id));
        Assert.Equal(Box, tree.At(15, 15)?.Id);
        Assert.Equal(Field, tree.At(5, 5)?.Id);
        Assert.Null(tree.At(50, 50));
        Assert.Null(tree.Find(new PartId(9, 9, 9)));
    }
}
