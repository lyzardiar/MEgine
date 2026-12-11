import { _decorator, Component, Node, SpriteFrame } from 'cc';

const { ccclass, property } = _decorator;

@ccclass('DemoMarker')
export class DemoMarker extends Component {
    @property
    note = '';

    @property(Node)
    target: Node | null = null;

    @property(SpriteFrame)
    reference: SpriteFrame | null = null;
}
