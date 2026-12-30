// Where people say they are: the names of countries and cities, and what the
// clock and the sky look like there. People share a country, or a time zone,
// whose name carries its largest city. Nothing here asks for a position.
import { lang, type Lang } from '../i18n'

// Every country's time zones, from the public domain tz database (zone.tab).
// A letter stands for the first part of a zone's name.
const parts: Record<string, string> = { f: 'Africa', m: 'America', q: 'Antarctica', r: 'Arctic', s: 'Asia', t: 'Atlantic', u: 'Australia', e: 'Europe', i: 'Indian', p: 'Pacific' }
const table =
  'AD eAndorra;AE sDubai;AF sKabul;AG mAntigua;AI mAnguilla;AL eTirane;AM sYerevan;AO fLuanda;AQ qMcMurdo qCasey qDavis qDumontDUrville qMawson qPalmer qRothera qSyowa qTroll qVostok;AR mArgentina/Buenos_Aires mArgentina/Cordoba mArgentina/Salta mArgentina/Jujuy mArgentina/Tucuman mArgentina/Catamarca mArgentina/La_Rioja mArgentina/San_Juan mArgentina/Mendoza mArgentina/San_Luis mArgentina/Rio_Gallegos mArgentina/Ushuaia;AS pPago_Pago;AT eVienna;AU uLord_Howe qMacquarie uHobart uMelbourne uSydney uBroken_Hill uBrisbane uLindeman uAdelaide uDarwin uPerth uEucla;AW mAruba;AX eMariehamn;AZ sBaku;BA eSarajevo;BB mBarbados;BD sDhaka;BE eBrussels;BF fOuagadougou;BG eSofia;BH sBahrain;BI fBujumbura;BJ fPorto-Novo;BL mSt_Barthelemy;BM tBermuda;BN sBrunei;BO mLa_Paz;BQ mKralendijk;BR mNoronha mBelem mFortaleza mRecife mAraguaina mMaceio mBahia mSao_Paulo mCampo_Grande mCuiaba mSantarem mPorto_Velho mBoa_Vista mManaus mEirunepe mRio_Branco;BS mNassau;BT sThimphu;BW fGaborone;BY eMinsk;BZ mBelize;CA mSt_Johns mHalifax mGlace_Bay mMoncton mGoose_Bay mBlanc-Sablon mToronto mIqaluit mAtikokan mWinnipeg mResolute mRankin_Inlet mRegina mSwift_Current mEdmonton mCambridge_Bay mInuvik mVancouver mCreston mDawson_Creek mFort_Nelson mWhitehorse mDawson;CC iCocos;CD fKinshasa fLubumbashi;CF fBangui;CG fBrazzaville;CH eZurich;CI fAbidjan;CK pRarotonga;CL mSantiago mCoyhaique mPunta_Arenas pEaster;CM fDouala;CN sShanghai sUrumqi;CO mBogota;CR mCosta_Rica;CU mHavana;CV tCape_Verde;CW mCuracao;CX iChristmas;CY sNicosia sFamagusta;CZ ePrague;DE eBerlin eBusingen;DJ fDjibouti;DK eCopenhagen;DM mDominica;DO mSanto_Domingo;DZ fAlgiers;EC mGuayaquil pGalapagos;EE eTallinn;EG fCairo;EH fEl_Aaiun;ER fAsmara;ES eMadrid fCeuta tCanary;ET fAddis_Ababa;FI eHelsinki;FJ pFiji;FK tStanley;FM pChuuk pPohnpei pKosrae;FO tFaroe;FR eParis;GA fLibreville;GB eLondon;GD mGrenada;GE sTbilisi;GF mCayenne;GG eGuernsey;GH fAccra;GI eGibraltar;GL mNuuk mDanmarkshavn mScoresbysund mThule;GM fBanjul;GN fConakry;GP mGuadeloupe;GQ fMalabo;GR eAthens;GS tSouth_Georgia;GT mGuatemala;GU pGuam;GW fBissau;GY mGuyana;HK sHong_Kong;HN mTegucigalpa;HR eZagreb;HT mPort-au-Prince;HU eBudapest;ID sJakarta sPontianak sMakassar sJayapura;IE eDublin;IL sJerusalem;IM eIsle_of_Man;IN sKolkata;IO iChagos;IQ sBaghdad;IR sTehran;IS tReykjavik;IT eRome;JE eJersey;JM mJamaica;JO sAmman;JP sTokyo;KE fNairobi;KG sBishkek;KH sPhnom_Penh;KI pTarawa pKanton pKiritimati;KM iComoro;KN mSt_Kitts;KP sPyongyang;KR sSeoul;KW sKuwait;KY mCayman;KZ sAlmaty sQyzylorda sQostanay sAqtobe sAqtau sAtyrau sOral;LA sVientiane;LB sBeirut;LC mSt_Lucia;LI eVaduz;LK sColombo;LR fMonrovia;LS fMaseru;LT eVilnius;LU eLuxembourg;LV eRiga;LY fTripoli;MA fCasablanca;MC eMonaco;MD eChisinau;ME ePodgorica;MF mMarigot;MG iAntananarivo;MH pMajuro pKwajalein;MK eSkopje;ML fBamako;MM sYangon;MN sUlaanbaatar sHovd;MO sMacau;MP pSaipan;MQ mMartinique;MR fNouakchott;MS mMontserrat;MT eMalta;MU iMauritius;MV iMaldives;MW fBlantyre;MX mMexico_City mCancun mMerida mMonterrey mMatamoros mChihuahua mCiudad_Juarez mOjinaga mMazatlan mBahia_Banderas mHermosillo mTijuana;MY sKuala_Lumpur sKuching;MZ fMaputo;NA fWindhoek;NC pNoumea;NE fNiamey;NF pNorfolk;NG fLagos;NI mManagua;NL eAmsterdam;NO eOslo;NP sKathmandu;NR pNauru;NU pNiue;NZ pAuckland pChatham;OM sMuscat;PA mPanama;PE mLima;PF pTahiti pMarquesas pGambier;PG pPort_Moresby pBougainville;PH sManila;PK sKarachi;PL eWarsaw;PM mMiquelon;PN pPitcairn;PR mPuerto_Rico;PS sGaza sHebron;PT eLisbon tMadeira tAzores;PW pPalau;PY mAsuncion;QA sQatar;RE iReunion;RO eBucharest;RS eBelgrade;RU eKaliningrad eMoscow eKirov eVolgograd eAstrakhan eSaratov eUlyanovsk eSamara sYekaterinburg sOmsk sNovosibirsk sBarnaul sTomsk sNovokuznetsk sKrasnoyarsk sIrkutsk sChita sYakutsk sKhandyga sVladivostok sUst-Nera sMagadan sSakhalin sSrednekolymsk sKamchatka sAnadyr;UA eSimferopol eKyiv;RW fKigali;SA sRiyadh;SB pGuadalcanal;SC iMahe;SD fKhartoum;SE eStockholm;SG sSingapore;SH tSt_Helena;SI eLjubljana;SJ rLongyearbyen;SK eBratislava;SL fFreetown;SM eSan_Marino;SN fDakar;SO fMogadishu;SR mParamaribo;SS fJuba;ST fSao_Tome;SV mEl_Salvador;SX mLower_Princes;SY sDamascus;SZ fMbabane;TC mGrand_Turk;TD fNdjamena;TF iKerguelen;TG fLome;TH sBangkok;TJ sDushanbe;TK pFakaofo;TL sDili;TM sAshgabat;TN fTunis;TO pTongatapu;TR eIstanbul;TT mPort_of_Spain;TV pFunafuti;TW sTaipei;TZ fDar_es_Salaam;UG fKampala;UM pMidway pWake;US mNew_York mDetroit mKentucky/Louisville mKentucky/Monticello mIndiana/Indianapolis mIndiana/Vincennes mIndiana/Winamac mIndiana/Marengo mIndiana/Petersburg mIndiana/Vevay mChicago mIndiana/Tell_City mIndiana/Knox mMenominee mNorth_Dakota/Center mNorth_Dakota/New_Salem mNorth_Dakota/Beulah mDenver mBoise mPhoenix mLos_Angeles mAnchorage mJuneau mSitka mMetlakatla mYakutat mNome mAdak pHonolulu;UY mMontevideo;UZ sSamarkand sTashkent;VA eVatican;VC mSt_Vincent;VE mCaracas;VG mTortola;VI mSt_Thomas;VN sHo_Chi_Minh;VU pEfate;WF pWallis;WS pApia;YE sAden;YT iMayotte;ZA fJohannesburg;ZM fLusaka;ZW fHarare'
/** Names a browser may still use for zones that were renamed. */
const older: Record<string, string> = {
  'Asia/Calcutta': 'Asia/Kolkata',
  'Asia/Katmandu': 'Asia/Kathmandu',
  'Asia/Rangoon': 'Asia/Yangon',
  'Asia/Saigon': 'Asia/Ho_Chi_Minh',
  'America/Buenos_Aires': 'America/Argentina/Buenos_Aires',
  'America/Catamarca': 'America/Argentina/Catamarca',
  'America/Cordoba': 'America/Argentina/Cordoba',
  'America/Jujuy': 'America/Argentina/Jujuy',
  'America/Mendoza': 'America/Argentina/Mendoza',
  'America/Coral_Harbour': 'America/Atikokan',
  'America/Godthab': 'America/Nuuk',
  'America/Indianapolis': 'America/Indiana/Indianapolis',
  'America/Louisville': 'America/Kentucky/Louisville',
  'Africa/Asmera': 'Africa/Asmara',
  'Atlantic/Faeroe': 'Atlantic/Faroe',
  'Europe/Kiev': 'Europe/Kyiv',
  'Pacific/Enderbury': 'Pacific/Kanton',
  'Pacific/Ponape': 'Pacific/Pohnpei',
  'Pacific/Truk': 'Pacific/Chuuk',
}
/** So few people keep this time that the country counts as having one. */
const rare = ['Asia/Urumqi', 'Pacific/Chatham']
let known: Map<string, string[]> | undefined
const zones = () =>
  (known ??= new Map(
    table.split(';').map((row) => {
      const [country, ...rest] = row.split(' ')
      return [country, rest.map((z) => `${parts[z[0]]}/${z.slice(1)}`)]
    }),
  ))
export const countryOf = (zone: string) =>
  [...zones()].find(([, list]) => list.includes(older[zone] ?? zone))?.[0] ?? ''
/** This computer's time zone, under its present name. Empty when the system
 * gives one without a place, like UTC. */
export const myZone = () => {
  const zone = Intl.DateTimeFormat().resolvedOptions().timeZone ?? ''
  return countryOf(zone) ? (older[zone] ?? zone) : ''
}

// i18n-ok-start
const cities: Record<Lang, Record<string, string>> = {
  en: { Ho_Chi_Minh: 'Ho Chi Minh City' },
  ko: { Seoul: '서울', Pyongyang: '평양', Tokyo: '도쿄', Shanghai: '상하이', Hong_Kong: '홍콩', Macau: '마카오', Taipei: '타이베이', Singapore: '싱가포르', Bangkok: '방콕', Ho_Chi_Minh: '호찌민', Kuala_Lumpur: '쿠알라룸푸르', Jakarta: '자카르타', Manila: '마닐라', Kolkata: '콜카타', Karachi: '카라치', Dhaka: '다카', Colombo: '콜롬보', Kathmandu: '카트만두', Yangon: '양곤', Phnom_Penh: '프놈펜', Vientiane: '비엔티안', Ulaanbaatar: '울란바토르', Almaty: '알마티', Tashkent: '타슈켄트', Dubai: '두바이', Riyadh: '리야드', Qatar: '카타르', Tehran: '테헤란', Jerusalem: '예루살렘', Istanbul: '이스탄불', Moscow: '모스크바', Kyiv: '키이우', London: '런던', Dublin: '더블린', Lisbon: '리스본', Madrid: '마드리드', Paris: '파리', Brussels: '브뤼셀', Amsterdam: '암스테르담', Berlin: '베를린', Zurich: '취리히', Vienna: '빈', Rome: '로마', Prague: '프라하', Warsaw: '바르샤바', Budapest: '부다페스트', Athens: '아테네', Bucharest: '부쿠레슈티', Sofia: '소피아', Copenhagen: '코펜하겐', Stockholm: '스톡홀름', Oslo: '오슬로', Helsinki: '헬싱키', Cairo: '카이로', Casablanca: '카사블랑카', Lagos: '라고스', Nairobi: '나이로비', Accra: '아크라', Johannesburg: '요하네스버그', New_York: '뉴욕', Chicago: '시카고', Denver: '덴버', Phoenix: '피닉스', Los_Angeles: '로스앤젤레스', Anchorage: '앵커리지', Honolulu: '호놀룰루', Detroit: '디트로이트', Toronto: '토론토', Vancouver: '밴쿠버', Halifax: '핼리팩스', Edmonton: '에드먼턴', Mexico_City: '멕시코시티', Bogota: '보고타', Lima: '리마', Santiago: '산티아고', Caracas: '카라카스', Sao_Paulo: '상파울루', Buenos_Aires: '부에노스아이레스', Montevideo: '몬테비데오', Sydney: '시드니', Melbourne: '멜버른', Brisbane: '브리즈번', Perth: '퍼스', Adelaide: '애들레이드', Auckland: '오클랜드' },
}
/** What people call a country when its full name is long. */
const everyday: Record<Lang, Record<string, string>> = {
  en: { US: 'US', GB: 'UK', AE: 'UAE', HK: 'Hong Kong', MO: 'Macau' },
  ko: { ZA: '남아공', AE: 'UAE', HK: '홍콩', MO: '마카오' },
}
// i18n-ok-end
export const cityName = (zone: string) => {
  const name = (older[zone] ?? zone).split('/').at(-1) ?? ''
  return cities[lang()][name] ?? name.replace(/_/g, ' ')
}
export const countryName = (code: string) => {
  if (!/^[A-Z]{2}$/.test(code)) return ''
  const said = everyday[lang()][code]
  if (said) return said
  try {
    const name = new Intl.DisplayNames([lang()], { type: 'region' }).of(code)
    return !name || name === code ? '' : name
  } catch {
    return ''
  }
}

export type Place = { country: string; zone: string }
/** The place in one word: the city when that is what they chose to show. */
export const placeName = (p: Place) => (p.zone ? cityName(p.zone) : countryName(p.country))

const clocks = new Map<string, Intl.DateTimeFormat | null>()
function minutesIn(zone: string, at: number): number {
  let clock = clocks.get(zone)
  if (clock === undefined) {
    try {
      clock = new Intl.DateTimeFormat('en-GB', { timeZone: zone, hour: '2-digit', minute: '2-digit', hourCycle: 'h23' })
    } catch {
      clock = null
    }
    clocks.set(zone, clock)
  }
  if (!clock) return -1
  const [h, m] = clock.format(at).split(':').map(Number)
  return h * 60 + m
}
/** Minutes since midnight where they are. -1 when that is not known: a
 * country with several times does not say which one is theirs. */
export function minutesAt(p: Place, at = Date.now()): number {
  if (p.zone) return minutesIn(p.zone, at)
  const all = (zones().get(p.country) ?? []).filter((z) => !rare.includes(z))
  if (!all.length) return -1
  const first = minutesIn(all[0], at)
  return all.every((z) => minutesIn(z, at) === first) ? first : -1
}

export type Sky = 'dawn' | 'morning' | 'day' | 'evening' | 'night'
export const skyAt = (minutes: number): Sky => {
  const h = Math.floor(minutes / 60)
  return h < 6 ? 'dawn' : h < 11 ? 'morning' : h < 17 ? 'day' : h < 21 ? 'evening' : 'night'
}
