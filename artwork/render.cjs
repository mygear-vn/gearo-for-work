// Run from repository root with Node 22.2+ and @resvg/resvg-js 2.6.2.
const { Resvg } = require('@resvg/resvg-js')
const { writeFileSync: save, mkdtempSync, mkdirSync } = require('node:fs')
const { crc32 } = require('node:zlib')
const { execFileSync } = require('node:child_process')

const ink = '#211e1b', red = '#d62814', cream = '#fff9ea', aqua = '#92c9c5'
const path = (d, fill, width=0, stroke=ink) =>
  `<path d="${d}" fill="${fill}" stroke="${stroke}" stroke-width="${width}"/>`
const ellipse = (x,y,w,h,c) => `<ellipse cx="${x}" cy="${y}" rx="${w}" ry="${h}" fill="${c}"/>`
const group = (transform, body) => `<g transform="${transform}">${body}</g>`
const pair = body => body + group('translate(256 0) scale(-1 1)',body)
const gradient = (id,...colors) => `<linearGradient id="${id}" x2="0" y2="1">${colors.map((c,i)=>
  `<stop offset="${i/(colors.length-1)}" stop-color="${c}"/>`).join('')}</linearGradient>`
const defs = [
  gradient('tile','#fff9ec','#eee4d1'),
  gradient('rim','#ede1c8','#ad9e85'),
  gradient('eye','#201a17','#45271d','#a54a28'),
].join('')
const svg = body => `<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 256 256" stroke-linejoin="round" stroke-linecap="round"><defs>${defs}</defs>${body}</svg>`
const tile = 'M94 25H162C214 25 231 42 231 94V162C231 214 214 231 162 231H94C42 231 25 214 25 162V94C25 42 42 25 94 25Z'
const ear = path('M50 132Q20 95 29 29Q31 11 46 17Q75 27 111 68L94 117Z',red,5)
 + path('M31 69Q28 8 45 20Q68 29 80 43L67 39L70 48L52 41L33 79Z','#493328')
 + path('M56 104Q32 79 42 36Q45 28 58 42Q77 60 85 83Z','#e9b398',3)
 + path('M58 101Q37 74 45 38Q55 44 63 64L53 60L63 77L53 74L69 94Z',cream)
const head = 'M128 230Q97 230 40 199L49 196Q28 188 18 168L31 165L21 156Q40 153 42 122Q43 68 111 60Q124 58 136 43Q141 48 140 57L157 54L153 62Q214 75 214 122Q216 153 235 156L225 165L238 168Q228 188 207 196L216 199Q159 230 128 230Z'
const base = pair(ear) + path(head,red,5)
 + pair(path('M24 157Q46 151 46 116L60 110Q52 152 33 156L45 158L30 165L35 164Z','#ae2112'))
 + path('M23 170L55 165L46 161Q66 159 85 168Q110 171 128 162Q146 171 171 168Q190 159 210 161L201 165L233 170Q221 189 199 195L209 199Q159 228 128 228Q97 228 47 199L57 195Q35 189 23 170','#ead8be')
 + path('M31 174Q77 187 128 171Q179 187 225 174Q188 207 128 219Q68 207 31 174',cream)
 + pair(path('M42 139L38 114L69 90L76 114Z','#403c35',4)+path('M46 115L54 109L55 121L47 128Z',red)
 + path('M82 115Q102 113 108 129Q99 130 82 115',cream))
const lens = 'M128 79Q93 79 70 89Q63 92 70 109Q72 114 101 109C116 107 113 95 128 95C143 95 140 107 155 109Q184 114 186 109Q193 92 186 89Q163 79 128 79Z'
function visor(scan) {
  return path(lens,'#303637',26)+path(lens,'#303637',19,'url(#rim)')
    + path(lens,'#303637',5)
    + path('M77 108L90 85L102 83L88 108ZM94 107L107 82L112 82L99 106ZM151 83L163 108L174 109L162 85Z','#fff9ea2b')
    + path('M74 99L89 96L95 91Q128 84 161 91L167 96L182 99','none',3,aqua)
    + pair(ellipse(74,99,3,3,aqua))
    + ellipse(95+66*scan,89+2*Math.pow(2*scan-1,2),4,2.3,'white')
}
function eye(blink,gaze,happy) {
  if (happy || blink < .2) return path('M69 157Q85 134 102 157','none',6)
  return group(`translate(0 151) scale(1 ${blink}) translate(0 -151)`,
    ellipse(86,151,21,24,ink)+ellipse(86,153,18,20,'#fff')+
    group(`translate(${gaze} 0)`,ellipse(88,153,15,20,'url(#eye)')+ellipse(88,148,12,15,'#191713')
      +ellipse(82,142,5,6,'white')+ellipse(94,147,2.4,2.4,'white')+ellipse(94,164,3,2.5,'#eeb579')))
}
function face({blink=1,gaze=0,happy=false,wink=false,focus=false,talk=0,scan=.5}={}) {
  return base + visor(scan) + eye(blink,gaze,happy)
    + group('translate(256 0) scale(-1 1)',eye(blink,-gaze,happy||wink))
    + path('M119 168C119 163 137 163 137 168Q128 182 119 168',ink,2)
    + ellipse(126,167,4,1.4,'#836f5f')
    + (focus ? path('M119 191Q128 186 137 191','none',4) :
      group(`translate(128 182) scale(1 ${1+talk})`,
        path('M-20 1Q0 46 20 1Z','#60291f',3)
        + path('M-10 15Q0 8 10 15Q0 28 -10 15','#e98572')
        + path('M-15 4L-10 10L-8 4M15 4L10 10L8 4','#fff')
        + path('M-25 -2Q-17 7 0 0Q17 7 25 -2','none',4)))
}
const star = (x,y,s) => group(`translate(${x} ${y}) scale(${s})`,path('M0 -17Q2 -2 15 0Q2 2 0 17Q-2 2 -15 0Q-2 -2 0 -17','#ffda83',3,ink))
// Nothing may cross the tile: since macOS 26 an icon with another outline gets a grey plate around it.
const icon = svg(path(tile,'url(#tile)',1.5,'#c2b9a8')+
  group('translate(33 37) scale(.742)',face()))
save('artwork/Gearo.svg',icon)
function png(source,size) {
  return new Resvg(source,{fitTo:{mode:'width',value:size}}).render().asPng()
}
const dir = mkdtempSync('/tmp/gearo-')+'/Gearo.iconset'
mkdirSync(dir)
// 16 and 32 pt are left to macOS: at that size the tile edge is too soft and also gets the plate.
for (const pt of [128,256,512]) for (const scale of [1,2]) {
  const size = pt*scale
  save(dir+'/icon_'+pt+'x'+pt+(scale===2?'@2x':'')+'.png',png(icon,size))
}
execFileSync('iconutil',['-c','icns',dir,'-o','packaging/macos/Gearo.icns'])
save('artwork/Gearo.png',png(icon,1024))

// Independent full frames keep transparency correct when the silhouette moves.
function word(n) {
  const b = Buffer.alloc(4)
  b.writeUInt32BE(n)
  return b
}
function chunk(type,...data) {
  const body = Buffer.concat([Buffer.from(type),...data])
  return Buffer.concat([word(body.length-4),body,word(crc32(body))])
}
function apng(frames,repeat) {
  const parts = [frames[0].subarray(0,33),chunk('acTL',word(frames.length),word(repeat?0:1))]
  let seq = 0
  frames.forEach((frame,i)=>{
    parts.push(chunk('fcTL',word(seq++),frame.subarray(16,24),word(0),word(0),Buffer.from([0,1,0,20,0,0])))
    for(let off=33;off<frame.length;) {
      const end = off+frame.readUInt32BE(off)+12
      if(frame.toString('ascii',off+4,off+8)==='IDAT')
        parts.push(i===0 ? frame.subarray(off,end) : chunk('fdAT',word(seq++),frame.subarray(off+8,end-4)))
      off=end
    }
  })
  return Buffer.concat([...parts,chunk('IEND')])
}

const poses = {hello:28,thinking:40,reading:32,speaking:32,success:28,attention:24}
const folder = 'apps/macos/Sources/GearoForWork/Mascots/'
const pulse = (t,center,width) => Math.max(0,1-Math.abs(t-center)/width)
function pose(name,t) {
  const a = 2*Math.PI*t, wave = Math.sin(a), lift = (1-Math.cos(a))/2
  const options = {scan:lift,blink:1-pulse(t,.75,.065)}
  let x=0,y=0,tilt=0,extra=''
  switch(name) {
    case 'hello':
      tilt = -10*lift
      y = -10*lift
      options.wink = t>.27 && t<.49
      extra = star(215,126,.65+lift*.58)+star(232,97,.3+lift*.28)
      break
    case 'thinking':
      options.focus=true
      options.gaze=3*lift
      tilt=6*lift
      extra=group('translate(171 36)',path('M0 -22H56Q78 -22 78 0Q78 22 56 22H24L7 34V22Q-21 22 -21 0Q-21 -22 0 -22',ink,4,aqua)
        +[6,28,50].map((x,i)=>ellipse(x,-5*Math.sin(a-i),6,6,aqua)).join(''))
      break
    case 'reading':
      options.focus=true
      options.gaze=3*wave
      y=6*lift
      extra=group('translate(174 159)',path('M0 0H52L67 15V79H0Z',cream,5,ink)
        +path('M52 0V16H67M13 30H52M13 45H52M13 60H35','none',5,'#465856')
        +path(`M-5 ${10+lift*57}h77`,'none',6,'#398a84'))
      break
    case 'speaking':
      options.talk=-.68*Math.sin(a*2)**2
      y=-4*lift
      extra=[0,1,2].map(i=>{const h=7+13*Math.sin(a+i)**2
        const d=`M${208+15*i} ${141-h}v${2*h}`
        return path(d,'none',13,ink)+path(d,'none',7,aqua)}).join('')
      break
    case 'success':
      options.happy=true
      y=-15*lift
      extra=star(42,79,.55+lift*.5)+group(`translate(204 184) scale(${1+.17*lift})`,
        ellipse(0,0,38,38,ink)+ellipse(0,0,33,33,'#96bf91')+path('M-16 0L-5 11L17 -12','none',9,ink))
      break
    case 'attention':
      options.focus=true
      x=10*Math.sin(3*a)*(1-t)
      extra=group(`translate(210 53) rotate(${wave*9})`,ellipse(0,0,34,34,ink)+ellipse(0,0,29,29,'#efb751')
        +path('M0 -15V3','none',9,ink)+ellipse(0,15,5,5,ink))
  }
  return group(`translate(${8+x} ${33+y}) scale(.82) rotate(${tilt} 128 128)`,face(options))+extra
}
for(const [name,n] of Object.entries(poses)){
  const loop=['thinking','reading','speaking'].includes(name)
  const frames=Array.from({length:n},(_,i)=>png(svg(pose(name,i/(loop?n:n-1))),160))
  save(folder+name+'.png',apng(frames,loop))
}
